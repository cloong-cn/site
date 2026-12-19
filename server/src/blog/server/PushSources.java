package blog.server;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** One admin process owns this small registry outside the published tree. Never persist bearer tokens. */
final class PushSources {
  private static final int LIMIT = 32;
  private final Path file;
  private final String url;
  private final String configured;
  private record Source(String id, String name, String hash, boolean enabled, long success, long failed,
                        List<?> recent) {
    Map<String, Object> view() {
      return Map.of("id", id, "name", name, "enabled", enabled, "success", success, "failed", failed, "recent", recent);
    }
    Map<String, Object> stored() {
      var row = new LinkedHashMap<>(view());
      row.put("hash", hash);
      return row;
    }
  }

  private static String digest(String key) {
    return HexFormat.of().formatHex(Guard.sha256(key.getBytes(StandardCharsets.UTF_8)));
  }

  PushSources(AdminConfig cfg) {
    file = cfg.base.resolve(".push-sources.json");
    url = cfg.siteUrl + cfg.path + "/api/ingest/draft";
    configured = cfg.ingestKey.isEmpty() ? "" : digest(cfg.ingestKey);
  }

  // Remember a revoked config token across restarts. Only a different config value re-enrols it.
  private final Map<String, Source> sources = new LinkedHashMap<>();
  private String lastConfig = "";
  private boolean loaded;
  private void load() {
    if (loaded) return;
    sources.clear();
    try {
      var state = (Map<?, ?>) Json.parseLarge(Files.readString(file));
      lastConfig = (String) state.get("config");
      for (Object item : (List<?>) state.get("sources")) {
        var row = (Map<?, ?>) item;
        String id = (String) row.get("id");
        sources.put(id, new Source(id, (String) row.get("name"), (String) row.get("hash"),
            (boolean) row.get("enabled"), (long) row.get("success"), (long) row.get("failed"), (List<?>) row.get("recent")));
      }
    } catch (NoSuchFileException firstRun) {
      lastConfig = "";
    } catch (IOException | RuntimeException e) {
      throw new Http.Fail(503, "registry", "无法读取直推配置，请检查 .push-sources.json");
    }
    if (!configured.isEmpty() && !configured.equals(lastConfig)) {
      sources.put("config", new Source("config", "配置文件接口", configured, true, 0, 0, List.of()));
      lastConfig = configured;
    }
    loaded = true;
  }

  private void save() {
    loaded = false;
    try {
      Path tmp = Files.createTempFile(file.getParent(), ".push-", ".tmp");
      try {
        Files.writeString(tmp, Json.write(Map.of("config", lastConfig,
            "sources", sources.values().stream().map(Source::stored).toList())));
        Files.move(tmp, file, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
        loaded = true;
      } finally {
        Files.deleteIfExists(tmp);
      }
    } catch (IOException e) {
      throw new Http.Fail(503, "registry", "无法保存直推配置，请检查网站目录写权限");
    }
  }

  private boolean visible(Source s) {
    return !s.id.equals("config") || !configured.isEmpty();
  }

  synchronized Map<String, Object> list() {
    load();
    return Map.of("url", url, "sources", sources.values().stream().filter(this::visible).map(Source::view).toList());
  }

  synchronized Map<String, Object> change(String action, Map<String, Object> input) {
    load();
    boolean create = action.equals("create");
    Source old = create ? null : sources.get(input.get("id"));
    if (!create && (old == null || !visible(old))) throw new Http.Fail(404, "missing", "接口不存在，请刷新");
    if (create && sources.size() >= LIMIT) throw new Http.Fail(400, "limit", "最多创建 32 个接口");
    boolean issue = create || action.equals("rotate");
    if (issue && !url.startsWith("https://")) throw new Http.Fail(400, "https", "请先配置 HTTPS 站点域名");
    String token = issue ? Guard.randomToken(32) : "";
    String id = create ? Guard.randomToken(12) : old.id;
    switch (action) {
      case "create", "rename" -> {
        String name = input.get("name") instanceof String n ? n.strip() : "";
        if (name.isEmpty() || name.length() > 48 || name.chars().anyMatch(Character::isISOControl))
          throw new Http.Fail(400, "name", "请填写 1 至 48 字的接口名称");
        if (sources.values().stream().anyMatch(s -> visible(s) && s != old && s.name.equalsIgnoreCase(name)))
          throw new Http.Fail(409, "duplicate", "接口名称已被使用");
        sources.put(id, create ? new Source(id, name, digest(token), true, 0, 0, List.of())
            : new Source(id, name, old.hash, old.enabled, old.success, old.failed, old.recent));
      }
      case "enable", "disable" -> sources.put(id, new Source(id, old.name, old.hash, action.equals("enable"),
          old.success, old.failed, old.recent));
      case "rotate" -> {
        sources.remove(id);
        if (id.equals("config")) id = Guard.randomToken(12);
        sources.put(id, new Source(id, old.name, digest(token), old.enabled, old.success, old.failed, old.recent));
      }
      case "delete" -> sources.remove(id);
      default -> throw new Http.Fail(400, "action", "不支持的操作");
    }
    save();
    var result = new LinkedHashMap<>(list());
    if (issue) result.put("token", token);
    return result;
  }

  synchronized String authenticate(String key) {
    load();
    byte[] hash = digest(key).getBytes(StandardCharsets.US_ASCII);
    if (!url.startsWith("https://")) throw new Http.Fail(404, "not_found", "没有这个地址");
    boolean active = false;
    for (Source s : sources.values()) {
      if (!visible(s) || !s.enabled) continue;
      active = true;
      if (MessageDigest.isEqual(s.hash.getBytes(StandardCharsets.US_ASCII), hash)) return s.id;
    }
    if (!active) throw new Http.Fail(404, "not_found", "没有这个地址");
    throw new Http.Fail(401, "auth", "收稿令牌无效");
  }

  synchronized void record(String id, String slug, int status) {
    load();
    Source s = sources.get(id);
    if (s == null) return;
    var recent = new ArrayList<Object>();
    recent.add(Map.of("at", System.currentTimeMillis(), "slug", slug, "status", status));
    recent.addAll(s.recent.stream().limit(19).toList());
    boolean ok = status == 200 || status == 201;
    sources.put(id, new Source(id, s.name, s.hash, s.enabled, s.success + (ok ? 1 : 0), s.failed + (ok ? 0 : 1), recent));
    save();
  }
}
