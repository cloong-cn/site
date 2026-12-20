package blog.server;

import com.sun.net.httpserver.HttpServer;
import java.net.InetSocketAddress;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** SQLite integration test. The test deployment records exports without touching a live server. */
public class PublishTest {
  private static Posts.Post post(String slug, String body) {
    return new Posts.Post(slug, slug, "2026-01-01", List.of(), "", "", true, body, List.of());
  }

  public static void main(String[] args) throws Exception {
    if (!PublishTest.class.desiredAssertionStatus()) throw new IllegalStateException("Run with -ea");
    Path tmp = Files.createTempDirectory("batch-test-");
    String props = "site.origin=https://example.org\nadmin.path=/test-publish-path-123\nadmin.passwordHash=pbkdf2-sha256$test\n"
        + "admin.totpSecret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\nblog.base=" + tmp
        + "\ndb.engine=sqlite\ndb.file=" + tmp.resolve("test.sqlite") + "\n";
    AdminConfig cfg = AdminConfig.load(Files.writeString(tmp.resolve("admin.properties"), props));
    var db = new Db.Pool(cfg.db, 2);
    var jobs = new Jobs();
    var site = new Site(tmp, cfg.siteUrl);
    var http = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
    try {
      Files.createDirectories(site.src.resolve("scripts"));
      Files.createDirectories(site.src.resolve("deploy"));
      Files.createFile(site.src.resolve("scripts/build.mjs"));
      Files.writeString(site.src.resolve("deploy/build-site.sh"), """
          set -eu
          test "$3" = https://example.org
          echo "$1" >> ../calls
          test ! -f ../fail
          mkdir -p ../release/blog/old
          echo -n new > ../release/blog/old/redirect.txt
          ln -s release ../live
          """);
      var store = new Store(db);
      var admin = new Admin(cfg, db, store, site, jobs);
      var gate = new CountDownLatch(1);
      jobs.submit("hold", job -> gate.await());
      for (String slug : List.of("a", "b", "c")) {
        var saved = store.save(0, 0, post(slug, "first"), false, "save");
        store.schedule(saved.id(), 1000L);
      }
      admin.runDue();
      var a = store.findBySlug("a");
      store.save((long) a.get("id"), 1, post("a", "unconfirmed"), false, "save");
      var done = new CountDownLatch(1);
      jobs.submit("barrier", job -> done.countDown());
      gate.countDown();
      assert done.await(10, TimeUnit.SECONDS);
      assert Files.readAllLines(tmp.resolve("calls")).size() == 1;
      assert store.published().size() == 2;
      assert !Files.exists(site.next.resolve("blog/a.md"));
      assert Files.exists(site.next.resolve("blog/b.md")) && Files.exists(site.next.resolve("blog/c.md"));
      for (String slug : List.of("d", "e")) {
        var saved = store.save(0, 0, post(slug, "second"), false, "save");
        store.schedule(saved.id(), 1000L);
      }
      Files.createFile(tmp.resolve("fail"));
      admin.runDue();
      var failed = new CountDownLatch(1);
      jobs.submit("barrier", job -> failed.countDown());
      assert failed.await(10, TimeUnit.SECONDS);
      assert Files.readAllLines(tmp.resolve("calls")).size() == 2;
      assert store.published().size() == 2;
      http.createContext("/blog/", site::redirect);
      http.start();
      var client = HttpClient.newHttpClient();
      String base = "http://127.0.0.1:" + http.getAddress().getPort() + "/blog/";
      var response = client.send(HttpRequest.newBuilder(URI.create(base + "old/?from=feed")).build(), HttpResponse.BodyHandlers.discarding());
      assert response.statusCode() == 301;
      assert response.headers().firstValue("location").orElseThrow().equals("/blog/new/?from=feed");
      Files.writeString(site.live.resolve("blog/old/redirect.txt"), "//example.org");
      assert client.send(HttpRequest.newBuilder(URI.create(base + "old/")).build(), HttpResponse.BodyHandlers.discarding()).statusCode() == 404;
    } finally {
      http.stop(0);
      jobs.close();
      db.close();
      Site.deleteTree(tmp);
    }
  }
}
