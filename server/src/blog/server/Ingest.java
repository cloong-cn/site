package blog.server;

import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpsExchange;
import java.io.IOException;
import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.regex.Pattern;

/** Write-only draft ingestion. This route never uses sessions, accepts a post ID or submits jobs. */
final class Ingest {
  private Ingest() {}
  private static final int MAX_BYTES = 512 * 1024;
  private static final Set<String> FIELDS = Set.of("slug", "title", "date", "tags", "markdown");
  private static final Pattern SLUG = Pattern.compile("[A-Za-z0-9][A-Za-z0-9-]{0,119}");

  static void requireHttps(HttpExchange x) {
    // Only the local TLS terminator can assert the original scheme. Reject duplicate/combined headers.
    if (!(x instanceof HttpsExchange) && !(x.getRemoteAddress().getAddress().isLoopbackAddress()
        && List.of("https").equals(x.getRequestHeaders().get("X-Forwarded-Proto"))))
      throw new Http.Fail(403, "https_required", "仅允许 HTTPS");
  }

  static void receive(HttpExchange x, AdminConfig cfg, Store store, Guard.Limiter limiter, PushSources sources) throws IOException {
    String ip = Http.clientIp(x);
    String slug = "-";
    int status = 500;
    String source = null;
    try {
      requireHttps(x);
      if (!"POST".equals(x.getRequestMethod())) throw new Http.Fail(405, "method", "仅支持 POST");
      if (!limiter.allow("ingest:" + ip, 10, 60_000L)) throw rate(x);
      List<String> auth = x.getRequestHeaders().get("Authorization");
      String key = auth != null && auth.size() == 1 && auth.getFirst().startsWith("Bearer ")
          ? auth.getFirst().substring(7) : "";
      source = sources.authenticate(key);
      if (!limiter.allow("ingest", 10, 60_000L)) throw rate(x);

      Map<String, Object> data = Http.jsonBody(x, MAX_BYTES);
      if (!(data.get("slug") instanceof String name) || !SLUG.matcher(name).matches() || name.contains(key)
          || (!cfg.ingestKey.isEmpty() && name.contains(cfg.ingestKey)))
        throw new Http.Fail(400, "slug", "slug 以英文字母或数字开头，只能包含英文字母、数字和连字符，最长 120 字符");
      slug = name;
      if (slug.equals("archive")) throw new Http.Fail(409, "reserved", "这个地址已被博客归档占用");
      Posts.Post draft = draft(data, slug);
      // A large upload may still be in progress when the owner revokes its key.
      sources.authenticate(key);
      Store.Ingested result = store.ingest(draft);
      status = result.created() ? 201 : 200;
      Http.send(x, status, Map.of("id", result.id(), "slug", slug, "status", "draft",
          "editUrl", cfg.siteUrl + cfg.path + "/#/edit/" + result.id()), "no-store");
    } catch (Http.Fail e) {
      status = e.status;
      // When Content-Length triggers an early 413, unread bytes can reset the socket before
      // the client sees the response. Discard at most one request budget; never parse those bytes.
      if (status == 413 && x.getRequestHeaders().containsKey("Content-Length")) {
        x.getResponseHeaders().set("Connection", "close");
        try { x.getRequestBody().readNBytes(MAX_BYTES); } catch (IOException ignored) { /* disconnected */ }
      }
      throw e;
    } catch (Db.Unavailable e) {
      status = 503;
      throw new Http.Fail(status, "unavailable", "数据库暂时连不上");
    } catch (RuntimeException e) {
      // Database/driver errors may echo supplied values. Do not log exception messages here.
      Log.warn("ingest failure: %s", e.getClass().getSimpleName());
      throw new Http.Fail(500, "server", "收稿失败");
    } finally {
      if (source != null) {
        try { sources.record(source, slug, status); }
        catch (RuntimeException e) { Log.warn("ingest history unavailable"); }
      }
      Log.info("ingest time=%s ip=%s slug=%s status=%d", Instant.now(), ip, slug, status);
    }
  }

  private static Http.Fail rate(HttpExchange x) {
    x.getResponseHeaders().set("Retry-After", "60");
    return new Http.Fail(429, "rate", "请求过于频繁，请稍后重试");
  }

  private static Posts.Post draft(Map<String, Object> data, String slug) {
    if (!data.keySet().equals(FIELDS) || !(data.get("title") instanceof String title)
        || !(data.get("date") instanceof String date) || !(data.get("markdown") instanceof String body)
        || !(data.get("tags") instanceof List<?> tags) || tags.size() > 10
        || !tags.stream().allMatch(t -> t instanceof String s && !s.isBlank()))
      throw new Http.Fail(400, "fields", "需要 slug、title、date、tags（最多 10 个非空字符串）和 markdown");
    if (!date.matches("[0-9]{4}-[0-9]{2}-[0-9]{2}") || date.startsWith("0000"))
      throw new Http.Fail(400, "date", "请使用 YYYY-MM-DD 格式");
    if (body.isBlank() || body.indexOf('\0') >= 0) throw new Http.Fail(400, "body", "正文不能为空或含空字符");
    boolean weekly = slug.startsWith("ai-weekly-") || tags.contains("AI 周报");
    return Posts.fromEditor(Map.of("slug", slug, "title", title, "date", date, "tags", tags,
        "body", body, "extra", weekly ? List.of("series: AI 周报") : List.of()));
  }
}
