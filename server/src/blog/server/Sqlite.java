package blog.server;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.ArrayList;
import java.util.List;

/** Optional SQLite JDBC backend. Dates are ISO strings, timestamps are epoch milliseconds. */
final class Sqlite extends Db.Conn {
  private static final int APP_ID = 0x424c4f47;
  static final String NOW = "(CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER))";
  private final Connection conn;

  record Settings(Path file) implements Db.Settings {
    public String label() { return "SQLite " + file; }

    public Sqlite open() throws IOException {
      try {
        Connection c = DriverManager.getConnection("jdbc:sqlite:" + file);
        try (Statement s = c.createStatement()) {
          s.execute("PRAGMA busy_timeout = 5000");
          s.execute("PRAGMA foreign_keys = ON");
          return new Sqlite(c);
        } catch (SQLException e) {
          c.close();
          throw e;
        }
      } catch (SQLException e) {
        throw new IOException(e.getMessage(), e);
      }
    }
  }

  private Sqlite(Connection conn) { this.conn = conn; }

  /** Both services may start together. Only initialise an empty file, under the writer lock. */
  static void init(Settings settings) {
    try {
      Class.forName("org.sqlite.JDBC");
    } catch (ClassNotFoundException | LinkageError e) {
      throw new IllegalStateException("SQLite 需要 sqlite-jdbc.jar，请看 README 中的安装步骤", e);
    }
    try (Sqlite c = settings.open()) {
      c.query("BEGIN IMMEDIATE");
      try {
        int app = Integer.parseInt(c.query("PRAGMA application_id").get(0, "application_id"));
        int version = Integer.parseInt(c.query("PRAGMA user_version").get(0, "user_version"));
        if (app == 0 && version == 0 && c.query("SELECT 1 FROM sqlite_schema LIMIT 1").size() == 0) {
          if (c.query("SELECT " + NOW + " AS ms").get(0, "ms") == null)
            throw new IOException("请使用 SQLite 3.42 或更新版本的驱动");
          try (InputStream in = Sqlite.class.getResourceAsStream("/sqlite.sql")) {
            if (in == null) throw new IOException("缺少 sqlite.sql，请用 server/build.sh 构建");
            String ddl = new String(in.readAllBytes(), StandardCharsets.UTF_8);
            for (String sql : ddl.split(";")) if (!sql.isBlank()) c.query(sql.strip());
          }
          c.query("PRAGMA application_id = " + APP_ID);
          c.query("PRAGMA user_version = 1");
        } else if (app != APP_ID || version != 1) {
          throw new IOException("不是本站数据库或版本不兼容，请检查 db.file");
        }
        // Also initialize existing v1 files. The receipt is independent of article retention.
        c.query("CREATE TABLE IF NOT EXISTS weekly_receipt (digest TEXT PRIMARY KEY) STRICT");
        c.query("COMMIT");
      } catch (IOException | RuntimeException e) {
        c.query("ROLLBACK");
        throw e;
      }
      if (!"wal".equalsIgnoreCase(c.query("PRAGMA journal_mode = WAL").get(0, "journal_mode")))
        throw new IOException("SQLite 无法启用 WAL，请使用本地磁盘");
    } catch (IOException e) {
      throw new IllegalStateException("初始化 " + settings.label() + " 失败：" + e.getMessage(), e);
    }
  }

  @Override
  Db.Rows query(String sql, Object... params) {
    // SQLite's numbered parameters preserve repeated and out-of-order references, e.g. $2 before $1.
    try (PreparedStatement stmt = conn.prepareStatement(sql.replaceAll("\\$(\\d+)", "?$1"))) {
      for (int i = 0; i < params.length; i++) stmt.setObject(i + 1, params[i]);
      List<String> columns = new ArrayList<>();
      List<String[]> rows = new ArrayList<>();
      int count;
      if (stmt.execute()) {
        try (ResultSet result = stmt.getResultSet()) {
          var meta = result.getMetaData();
          for (int i = 1; i <= meta.getColumnCount(); i++) columns.add(meta.getColumnLabel(i));
          while (result.next()) {
            String[] values = new String[columns.size()];
            for (int j = 0; j < values.length; j++) values[j] = result.getString(j + 1);
            rows.add(values);
          }
        }
        count = rows.size();
      } else count = stmt.getUpdateCount();
      lastUsed = System.currentTimeMillis();
      return new Db.Rows(columns, rows, sql.split(" ", 2)[0] + " " + count);
    } catch (SQLException e) {
      int code = e.getErrorCode() & 255;
      if (code == 5 || code == 6 || code == 10) {
        broken = true;
        throw new Db.Unavailable("SQLite busy or unavailable", e);
      }
      String message = e.getMessage();
      throw new Db.Failure(code == 19 && message.contains("UNIQUE") ? "23505" : "sqlite-" + code, message);
    }
  }

  @Override
  public void close() {
    try { conn.close(); } catch (SQLException ignored) { /* discarded */ }
  }
}
