package blog.server;

import com.sun.net.httpserver.HttpServer;
import java.net.InetSocketAddress;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;
import java.util.concurrent.Executors;

/** HTTP requests against an isolated SQLite file or an explicitly supplied empty PostgreSQL test database. */
public class IngestTest {
  private static final String KEY = Guard.randomToken(32);
  private static final String MAIL = Guard.randomToken(32);
  private static final String PATH = "/test-draft-ingest-01";
  private static final String ROUTE = PATH + "/api/ingest/draft";
  private static final HttpClient CLIENT = HttpClient.newHttpClient();
  private static String base;

  private static Map<String, Object> payload(String slug) {
    return new HashMap<>(Map.of("slug", slug, "title", "本周 AI 工具", "date", "2026-12-18",
        "tags", List.of("AI", "每周速报"), "markdown", "## 观察\n\nMarkdown **原文**\n"));
  }

  private static HttpRequest.Builder post(String path, String token, Map<String, Object> body) {
    return HttpRequest.newBuilder(URI.create(base + path)).timeout(java.time.Duration.ofSeconds(8)).header("Content-Type", "application/json")
        .header("Authorization", "Bearer " + token).header("X-Real-IP", "192.0.2.17")
        .POST(HttpRequest.BodyPublishers.ofString(Json.write(body)));
  }

  private static Map<?, ?> send(HttpRequest.Builder b, int expected) throws Exception {
    var r = CLIENT.send(b.header("X-Forwarded-Proto", "https").build(), HttpResponse.BodyHandlers.ofString());
    assert r.statusCode() == expected : r.statusCode() + " instead of " + expected + ": " + r.body();
    assert !r.body().contains(KEY) && !r.body().contains(MAIL);
    return (Map<?, ?>) Json.parse(r.body());
  }

  private static long write(Map<String, Object> data, int status) throws Exception {
    var result = send(post(ROUTE, KEY, data), status);
    if (status >= 400) return -1;
    long id = (long) result.get("id");
    assert result.equals(Map.of("id", id, "slug", data.get("slug"), "status", "draft",
        "editUrl", "https://example.org" + PATH + "/#/edit/" + id)) : result;
    return id;
  }

  private static void resetLimits(HttpServer http, AdminConfig config, Db.Pool db, Store store) {
    http.removeContext(config.path + "/api/");
    http.createContext(config.path + "/api/", new Admin(config, db, store, new Site(config.base), null));
  }

  private static void manage(AdminConfig cfg) throws Exception {
    String code = Totp.code(Totp.decode(cfg.totpSecret), Totp.stepAt(System.currentTimeMillis()));
    var login = CLIENT.send(post(PATH + "/api/login", "", Map.of("password", "test-password", "code", code))
        .header("Origin", cfg.siteUrl).build(), HttpResponse.BodyHandlers.ofString());
    assert login.statusCode() == 200;
    String cookie = login.headers().firstValue("Set-Cookie").orElseThrow().split(";")[0];
    String api = PATH + "/api/sources";
    send(post(api + "/create", KEY, Map.of("name", "test")), 401);
    send(post(api + "/create", KEY, Map.of("name", "test")).header("Cookie", cookie), 403);
    var plain = post(api + "/create", "", Map.of("name", "test")).header("Cookie", cookie).header("Origin", cfg.siteUrl);
    assert CLIENT.send(plain.build(), HttpResponse.BodyHandlers.discarding()).statusCode() == 403;
    var newSource = send(post(api + "/create", "", Map.of("name", "Grok")).header("Cookie", cookie)
        .header("Origin", cfg.siteUrl), 200);
    String key = (String) newSource.get("token");
    assert key.length() >= 43;
    assert new PushSources(cfg).authenticate(key) != null;
    String id = (String) ((Map<?, ?>) ((List<?>) newSource.get("sources")).getLast()).get("id");
    var data = payload("managed");
    send(post(api, key, data).GET(), 401);
    send(post(ROUTE, key, data), 201);
    send(post(ROUTE, key, payload("archive")), 409);
    var list = send(post(api, "", Map.of()).header("Cookie", cookie).GET(), 200);
    assert !list.toString().contains(key) && !list.toString().contains("hash");
    var item = (Map<?, ?>) ((List<?>) list.get("sources")).getLast();
    assert item.get("success").equals(1L) && item.get("failed").equals(1L);
    assert ((List<?>) item.get("recent")).size() == 2;
    for (String action : List.of("rename", "disable", "enable", "rotate", "delete")) {
      var result = send(post(api + "/" + action, "", Map.of("name", "Renamed", "id", id))
          .header("Cookie", cookie).header("Origin", cfg.siteUrl), 200);
      switch (action) {
        case "rename" -> { assert result.toString().contains("Renamed"); }
        case "disable", "delete" -> {
          send(post(ROUTE, key, data), 401);
          try {
            new PushSources(cfg).authenticate(key);
            throw new AssertionError("revoked token accepted after restart");
          } catch (Http.Fail e) { assert e.status == 401; }
        }
        case "enable" -> send(post(ROUTE, key, data), 200);
        case "rotate" -> {
          send(post(ROUTE, key, data), 401);
          key = (String) result.get("token");
          send(post(ROUTE, key, data), 200);
        }
      }
      String saved = Files.readString(cfg.base.resolve(".push-sources.json"));
      assert !saved.contains(key) && !saved.contains(KEY);
    }
    send(post(api + "/delete", "", Map.of("id", "config")).header("Cookie", cookie).header("Origin", cfg.siteUrl), 200);
    assert ((List<?>) new PushSources(cfg).list().get("sources")).isEmpty();
  }

  public static void main(String[] args) throws Exception {
    if (!IngestTest.class.desiredAssertionStatus()) throw new IllegalStateException("Use -ea");
    Path tmp = Files.createTempDirectory("ingest-test-");
    Path conf = tmp.resolve("admin.properties");
    String props = "site.origin=https://example.org\nadmin.path=" + PATH + "\nadmin.passwordHash=pbkdf2-sha256$test\n"
        + "admin.totpSecret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP\nblog.base=" + tmp + "\nweekly.token=" + MAIL + "\n"
        + (args.length == 0 ? "db.engine=sqlite\ndb.file=" + tmp.resolve("test.sqlite") : Files.readString(Path.of(args[0]))) + "\n";
    for (String invalid : List.of("short", MAIL)) {
      try {
        AdminConfig.load(Files.writeString(conf, props + "ingest.token=" + invalid));
        throw new AssertionError("accepted invalid key");
      } catch (IllegalArgumentException expected) { assert !expected.getMessage().contains(invalid); }
    }
    String reused = props.replace("pbkdf2-sha256$test", Guard.hashPassword(KEY.toCharArray()));
    try {
      AdminConfig.load(Files.writeString(conf, reused + "ingest.token=" + KEY));
      throw new AssertionError("accepted the admin password as a token");
    } catch (IllegalArgumentException expected) { assert !expected.getMessage().contains(KEY); }
    AdminConfig disabled = AdminConfig.load(Files.writeString(conf, props.replace(PATH, PATH + "-off")));
    AdminConfig cfg = AdminConfig.load(Files.writeString(conf, props.replace("pbkdf2-sha256$test", Guard.hashPassword("test-password".toCharArray())) + "ingest.token=" + KEY));
    var http = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
    var db = new Db.Pool(cfg.db, 3);
    try (var threads = Executors.newVirtualThreadPerTaskExecutor()) {
      Store store = new Store(db);
      if (!store.list(false).isEmpty() || !store.list(true).isEmpty()) throw new IllegalStateException("Use an empty test DB");
      http.setExecutor(threads);
      for (var config : List.of(cfg, disabled))
        http.createContext(config.path + "/api/", new Admin(config, db, store, new Site(tmp), null));
      http.start();
      base = "http://127.0.0.1:" + http.getAddress().getPort();
      String slug = "ai-weekly-2026-w51";
      var data = payload(slug);
      assert CLIENT.send(post("/api/ingest/draft", KEY, data).build(), HttpResponse.BodyHandlers.discarding()).statusCode() == 404;
      send(post(disabled.path + "/api/ingest/draft", KEY, data), 404);
      assert CLIENT.send(post(ROUTE, KEY, data).build(), HttpResponse.BodyHandlers.discarding()).statusCode() == 403;
      send(post(ROUTE, KEY, data).header("X-Forwarded-Proto", "http"), 403);
      send(post(ROUTE, KEY, data).GET(), 405);
      send(post(ROUTE, MAIL, data), 401);
      send(post(ROUTE, KEY, data).header("Authorization", "Bearer extra"), 401);
      for (String route : List.of("posts/get?id=1", "posts/publish", "posts/trash", "import/ai-weekly"))
        send(post(PATH + "/api/" + route, KEY, data), 401);
      assert store.list(false).isEmpty();

      resetLimits(http, cfg, db, store);
      write(payload("bad_slug"), 400);
      write(payload("archive"), 409);
      for (var pair : Map.of("title", " ", "markdown", "", "date", "2026-02-30", "tags", List.of(17),
          "publish", true, "draft", false, "id", 1).entrySet()) {
        var invalid = payload(slug);
        invalid.put(pair.getKey(), pair.getValue());
        write(invalid, 400);
      }
      var tooBig = payload(slug);
      tooBig.put("markdown", "x".repeat(512 * 1024));
      write(tooBig, 413);
      write(data, 429);
      resetLimits(http, cfg, db, store);
      // Exercise the streaming limit even when the proxy supplied no Content-Length.
      send(post(ROUTE, KEY, data).POST(HttpRequest.BodyPublishers.ofInputStream(() ->
          new java.io.ByteArrayInputStream(Json.write(tooBig).getBytes(java.nio.charset.StandardCharsets.UTF_8)))), 413);
      assert store.list(false).isEmpty();

      resetLimits(http, cfg, db, store);
      long id = write(data, 201);
      assert store.current(id).post().extra().equals(List.of("series: AI 周报"));
      assert write(data, 200) == id && store.revisions(id).size() == 1;
      store.schedule(id, 1760000000123L);
      data.put("markdown", "更新稿");
      assert write(data, 200) == id && store.current(id).version() == 2;
      assert store.current(id).post().body().equals("更新稿") && store.published().isEmpty();
      assert store.claimDue(id) == null && store.get(id).get("publishAt") == null;
      store.schedule(id, 1760000000123L);
      int claimed = store.claimDue(id);
      assert claimed == 2 && store.claimDue(id) == null;
      data.put("title", "重新推送");
      write(data, 200);
      assert store.current(id).version() != claimed;
      store.markPublished(store.current(id));
      data.put("markdown", "不能覆盖");
      write(data, 409);
      var renamed = new Posts.Post("new-address", "改名", "2026-12-19", List.of(), "", "", true, "修改稿", List.of());
      store.save(id, 3, renamed, false, "save");
      write(data, 409);
      write(payload("new-address"), 409);
      assert store.current(id).post().equals(renamed);
      assert store.published().getFirst().post().body().equals("更新稿");
      store.markPublished(store.current(id));
      write(data, 409); // published redirect
      assert store.list(false).size() == 1;

      resetLimits(http, cfg, db, store);
      var personal = new Posts.Post("note", "手写", "2026-12-12", List.of(), "摘要", "", false, "手写草稿", List.of("series: 随笔"));
      long note = store.save(0, 0, personal, false, "save").id();
      assert write(payload("note"), 200) == note;
      var updated = store.current(note).post();
      assert updated.extra().equals(personal.extra()) && updated.description().equals("摘要") && !updated.comments();
      assert store.revisions(note).size() == 2;
      var requests = new ArrayList<java.util.concurrent.Future<Integer>>();
      for (int i = 0; i < 6; i++) requests.add(threads.submit(() -> CLIENT.send(
          post(ROUTE, KEY, payload("concurrent")).header("X-Forwarded-Proto", "https").build(),
          HttpResponse.BodyHandlers.discarding()).statusCode()));
      int created = 0;
      for (var future : requests) {
        int status = future.get();
        assert status == 200 || status == 201 : status;
        if (status == 201) created++;
      }
      assert created == 1 && store.list(false).size() == 3 && store.published().size() == 1;
      assert store.revisions((long) store.findBySlug("concurrent").get("id")).size() == 1;
      resetLimits(http, cfg, db, store);
      manage(cfg);
      resetLimits(http, cfg, db, store);
      send(post(ROUTE, KEY, data), 404);
      assert store.findBySlug("managed") != null;
      System.out.println("Ingest HTTP OK " + cfg.db.label());
    } finally {
      http.stop(0);
      db.close();
      Files.deleteIfExists(conf);
    }
  }
}
