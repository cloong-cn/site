package blog.server;

import java.io.Closeable;
import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.function.Function;

/** Shared parameterized statements, transaction boundaries, and text results. */
final class Db {
  private Db() {}

  sealed interface Settings permits Pg.Settings, Sqlite.Settings {
    String label();
    Conn open() throws IOException;
  }

  abstract static class Conn implements Closeable {
    boolean broken;
    long lastUsed = System.currentTimeMillis();
    abstract Rows query(String sql, Object... params);
    @Override public abstract void close();
  }

  static boolean yes(String value) { return "t".equals(value) || "1".equals(value); }

  /** An error reported by the server (SQLSTATE in {@link #state}); the connection is still usable afterwards. */
  static final class Failure extends RuntimeException {
    private static final long serialVersionUID = 1L;
    final String state;

    Failure(String state, String message) {
      super(state + ": " + message);
      this.state = state;
    }
  }

  /** The database could not be reached, or the pool is exhausted: the caller answers 503. */
  static final class Unavailable extends RuntimeException {
    private static final long serialVersionUID = 1L;

    Unavailable(String message, Throwable cause) { super(message, cause); }
  }

  /** Query result: column names and rows of text values (null for SQL NULL). */
  static final class Rows {
    final List<String> columns;
    final List<String[]> data;
    final String tag;

    Rows(List<String> columns, List<String[]> data, String tag) {
      this.columns = columns;
      this.data = data;
      this.tag = tag;
    }

    int size() { return data.size(); }

    String get(int row, String column) {
      int i = columns.indexOf(column);
      if (i < 0) throw new IllegalArgumentException("no column " + column);
      return data.get(row)[i];
    }

    List<Map<String, String>> maps() {
      List<Map<String, String>> out = new ArrayList<>();
      for (String[] r : data) {
        Map<String, String> m = new HashMap<>();
        for (int i = 0; i < columns.size(); i++) m.put(columns.get(i), r[i]);
        out.add(m);
      }
      return out;
    }
  }

  /** A handful of reusable connections. When all are busy for more than two seconds, callers get Unavailable. */
  static final class Pool {
    private final Settings settings;
    private final BlockingQueue<Conn> idle;
    private final Semaphore permits;

    final boolean sqlite;

    // The public API always uses epoch milliseconds. PostgreSQL stores timestamptz.
    String ms(String column) { return sqlite ? column : "(extract(epoch FROM " + column + ") * 1000)::bigint"; }
    String timestamp(String param) { return sqlite ? param : "to_timestamp(" + param + "::double precision / 1000)"; }
    String now() { return sqlite ? Sqlite.NOW : "now()"; }
    String ago(long seconds) {
      return sqlite ? now() + " - " + seconds * 1000 : "now() - interval '" + seconds + " seconds'";
    }

    Pool(Settings settings, int size) {
      this.settings = settings;
      sqlite = settings instanceof Sqlite.Settings;
      if (settings instanceof Sqlite.Settings file) Sqlite.init(file);
      this.idle = new ArrayBlockingQueue<>(size);
      this.permits = new Semaphore(size, true);
    }

    <T> T with(Function<Conn, T> work) {
      try {
        if (!permits.tryAcquire(2, TimeUnit.SECONDS)) throw new Unavailable("database busy", null);
      } catch (InterruptedException e) {
        Thread.currentThread().interrupt();
        throw new Unavailable("interrupted", e);
      }
      try {
        Conn c = idle.poll();
        if (c != null && System.currentTimeMillis() - c.lastUsed > 300_000) { /* long-idle connections may have been dropped along the way */
          c.close();
          c = null;
        }
        if (c != null) {
          try {
            return runOn(c, work);
          } catch (Unavailable e) {
            if (sqlite) throw e;
            /* a pooled connection had died (database restarted, network blip): one attempt on a fresh one */
          }
        }
        return runOn(open(), work);
      } finally {
        permits.release();
      }
    }

    /** Like with(), inside BEGIN … COMMIT: everything the work does happens, or none of it (any exception rolls back). */
    <T> T tx(Function<Conn, T> work) {
      return with(c -> {
        c.query(sqlite ? "BEGIN IMMEDIATE" : "BEGIN");
        try {
          T result = work.apply(c);
          c.query("COMMIT");
          return result;
        } catch (RuntimeException e) {
          if (!c.broken) {
            try {
              c.query("ROLLBACK");
            } catch (RuntimeException ignored) {
              c.broken = true;
            }
          }
          throw e;
        }
      });
    }

    /** Runs the work, then returns the connection to the pool, or closes it if it broke. */
    private <T> T runOn(Conn c, Function<Conn, T> work) {
      try {
        T result = work.apply(c);
        idle.offer(c);
        return result;
      } catch (RuntimeException e) {
        if (c.broken) c.close(); else idle.offer(c);
        throw e;
      }
    }

    private Conn open() {
      try {
        return settings.open();
      } catch (IOException e) {
        throw new Unavailable("cannot connect to the database: " + e.getMessage(), e);
      } catch (Failure e) {
        throw new Unavailable("database refused the connection: " + e.getMessage(), e);
      }
    }

    void close() {
      Conn c;
      while ((c = idle.poll()) != null) c.close();
    }
  }
}
