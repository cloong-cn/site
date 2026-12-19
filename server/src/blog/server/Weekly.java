package blog.server;

import com.sun.net.httpserver.HttpExchange;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.time.LocalDate;
import java.time.format.DateTimeParseException;
import java.time.temporal.IsoFields;
import java.util.HexFormat;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/** A write-only, draft-only endpoint for a scheduled weekly digest. */
final class Weekly {
  private Weekly() {}
  private static final Set<String> FIELDS = Set.of("id", "date", "subject", "body");

  static void receive(HttpExchange x, String key, Store store, Guard.Limiter limiter) throws IOException {
    if (key.isEmpty()) throw new Http.Fail(404, "not_found", "没有这个地址");
    if (!"POST".equals(x.getRequestMethod())) throw new Http.Fail(405, "method", "仅支持 POST");
    String auth = x.getRequestHeaders().getFirst("Authorization");
    if (auth == null || !MessageDigest.isEqual(("Bearer " + key).getBytes(StandardCharsets.UTF_8),
        auth.getBytes(StandardCharsets.UTF_8))) throw new Http.Fail(401, "auth", "周报导入令牌无效");
    if (!limiter.allow("weekly", 30, 60_000L)) throw new Http.Fail(429, "rate", "请稍后重试");
    Map<String, Object> input = Http.jsonBody(x, 512 * 1024);
    Posts.Post draft = draft(input);
    boolean created = store.addWeekly(digest((String) input.get("id")), draft);
    Http.send(x, created ? 201 : 200, Map.of("status", created ? "draft" : "duplicate"), "no-store");
  }

  static Posts.Post draft(Map<String, Object> input) {
    if (!input.keySet().equals(FIELDS) || !input.values().stream().allMatch(String.class::isInstance))
      throw new Http.Fail(400, "fields", "仅接收字符串 id、date、subject、body");
    if (!((String) input.get("id")).matches("[A-Za-z0-9._:@-]{1,160}"))
      throw new Http.Fail(400, "id", "消息 ID 格式不正确");
    String subject = Text.line((String) input.get("subject"), 250);
    String body = Text.block((String) input.get("body"), 120_000);
    if (subject.isBlank() || body.isBlank()) throw new Http.Fail(400, "empty", "主题与正文不能为空");
    LocalDate date;
    try {
      date = LocalDate.parse((String) input.get("date"));
      if (date.getYear() < 2000 || date.getYear() > 9999) throw new Http.Fail(400, "date", "年份超出范围");
    } catch (DateTimeParseException e) {
      throw new Http.Fail(400, "date", "请使用 YYYY-MM-DD 格式");
    }
    int year = date.get(IsoFields.WEEK_BASED_YEAR), week = date.get(IsoFields.WEEK_OF_WEEK_BASED_YEAR);
    String slug = String.format(Locale.ROOT, "ai-weekly-%04d-w%02d", year, week);
    String prefix = String.format(Locale.ROOT, "AI 周报 · %d 第 %02d 周", year, week);
    String topic = subject.replaceFirst("(?i)^(?:Grok[ ·｜|:：-]*)?AI *周报[ ·｜|:：-]*", "").strip();
    String title = Text.clip(prefix + (topic.isEmpty() ? "" : "｜" + topic), 115);
    // Treat the mail as text/Markdown. Drop remote image embeds, never import raw HTML.
    body = body.replaceAll("!\\[([^\\]\\n]*)\\]\\([^\\n)]*\\)", "$1")
        .replace("![", "[").replace("<", "&lt;").replace(">", "&gt;").strip();
    if (body.isEmpty()) throw new Http.Fail(400, "empty", "请提供文字正文");
    return Posts.fromEditor(Map.of("slug", slug, "title", title, "date", date.toString(),
        "tags", List.of("AI", "每周速报"), "body", body, "extra", List.of("series: AI 周报")));
  }

  private static String digest(String id) {
    try {
      return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(id.getBytes(StandardCharsets.UTF_8)));
    } catch (NoSuchAlgorithmException e) {
      throw new IllegalStateException(e);
    }
  }
}
