package blog.server;

import com.sun.net.httpserver.HttpServer;
import java.net.InetSocketAddress;
import java.net.URI;
import java.net.http.*;
import java.nio.file.*;
import java.util.*;

/** Run from the repository root with -ea. Optional argument: a new, isolated sample blog directory. */
public class WeeklyTest {
  private static final HttpClient CLIENT = HttpClient.newHttpClient();
  private static final String KEY = Guard.randomToken(32);
  private static final String PATH = "/weekly-testing-only-01";
  private static String base;

  private static void send(String route, String token, Map<?, ?> payload, int status) throws Exception {
    var request = HttpRequest.newBuilder(URI.create(base + route)).header("Content-Type", "application/json")
        .header("Authorization", "Bearer " + token).POST(HttpRequest.BodyPublishers.ofString(Json.write(payload))).build();
    var response = CLIENT.send(request, HttpResponse.BodyHandlers.ofString());
    assert response.statusCode() == status : response.statusCode() + " " + response.body();
  }

  public static void main(String[] args) throws Exception {
    if (!WeeklyTest.class.desiredAssertionStatus()) throw new IllegalStateException("Run with -ea");
    Path tmp = Files.createTempDirectory("weekly-test-");
    Path file = tmp.resolve("admin.properties");
    String props = "site.origin=https://example.org\nadmin.path=" + PATH + "\nadmin.passwordHash=pbkdf2-sha256$test\n"
        + "admin.totpSecret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\nblog.base=" + tmp
        + "\ndb.engine=sqlite\ndb.file=" + tmp.resolve("test.sqlite") + "\n";
    AdminConfig cfg = AdminConfig.load(Files.writeString(file, props + "weekly.token=" + KEY));
    AdminConfig disabled = AdminConfig.load(Files.writeString(file, props.replace(PATH, PATH + "-off")));
    Db.Pool db = new Db.Pool(cfg.db, 2);
    var http = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
    try {
      Store store = new Store(db);
      for (var config : List.of(cfg, disabled))
        http.createContext(config.path + "/api/", new Admin(config, db, store, new Site(tmp), null));
      http.start();
      base = "http://127.0.0.1:" + http.getAddress().getPort() + PATH;
      String route = "/api/import/ai-weekly";
      var payload = new HashMap<>(Map.of("id", "gmail:1", "date", "2021-01-01", "subject", "AI 周报",
          "body", "文字 <script>x</script> ![pic](https://example.org/image)"));
      send("-off" + route, KEY, payload, 404);
      send(route, "wrong", payload, 401);
      send("/api/posts", KEY, payload, 401);
      send(route, KEY, Map.of(), 400);
      payload.put("publish", "true");
      send(route, KEY, payload, 400);
      payload.remove("publish");
      send(route, KEY, payload, 201);
      long id = (long) store.findBySlug("ai-weekly-2020-w53").get("id");
      Posts.Post p = store.current(id).post();
      assert !p.body().contains("<script>") && !p.body().contains("https:");
      assert p.extra().contains("series: AI 周报");
      assert store.revisions(id).getFirst().get("kind").equals("import");
      store.save(id, 1, new Posts.Post(p.slug(), "已编辑", p.date(), p.tags(), "", "", true, "人工修改", p.extra()), false, "save");
      send(route, KEY, payload, 200);
      assert store.current(id).post().body().equals("人工修改") && store.revisions(id).size() == 2;
      payload.put("id", "gmail:2");
      send(route, KEY, payload, 409);
      payload.put("date", "2021-01-08");
      send(route, KEY, payload, 201);
      Path samples = args.length == 0 ? null : Files.createDirectory(Path.of(args[0]));
      for (Object row : (List<?>) Json.parse(Files.readString(Path.of("test/fixtures/weekly.json")))) {
        Map<?, ?> sample = (Map<?, ?>) row;
        send(route, KEY, sample, 201);
        var entry = store.list(false).stream().filter(r -> r.get("date").equals(sample.get("date"))).findFirst().orElseThrow();
        Posts.Post issue = store.current((long) entry.get("id")).post();
        if (samples != null) Files.writeString(samples.resolve(issue.slug() + ".md"), Posts.toFile(issue, false, List.of(), null));
      }
      assert store.published().isEmpty() && store.list(false).stream().allMatch(r -> r.get("state").equals("draft"));
      System.out.println("Weekly HTTP + SQLite OK");
    } finally {
      http.stop(0);
      db.close();
    }
  }
}
