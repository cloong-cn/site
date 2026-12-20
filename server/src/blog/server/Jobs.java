package blog.server;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.List;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Saving and publishing take a few seconds (the site is rebuilt), so they run one at a time in the background; the
 * admin page polls GET /api/admin/jobs/{id} for the outcome and the log.
 */
final class Jobs {
  interface Work {
    void run(Job job) throws Exception;
  }

  static final class Job {
    final String id = Guard.randomToken(12);
    final String label;
    final long created = System.currentTimeMillis();
    volatile String state = "queued";
    volatile int step;
    volatile Job progress = this;

    void fail(Http.Fail f) {
      error = f.getMessage();
      code = f.code;
      state = "failed";
    }
    volatile String error;
    volatile String code;
    volatile long ended;
    final Map<String, Object> result = new ConcurrentHashMap<>();
    private final StringBuilder log = new StringBuilder();

    Job(String label) { this.label = label; }

    void say(String line) {
      synchronized (log) {
        if (log.length() < 200_000) log.append(line).append('\n');
      }
    }

    Map<String, Object> view() {
      Map<String, Object> m = new LinkedHashMap<>();
      m.put("id", id);
      m.put("label", label);
      m.put("state", state);
      Job source = progress;
      m.put("step", source.step);
      m.put("error", error);
      m.put("code", code);
      m.put("created", created);
      m.put("ended", ended == 0 ? null : ended);
      synchronized (source.log) {
        m.put("log", source.log.toString());
      }
      m.put("result", Map.copyOf(result));
      return m;
    }
  }

  private final ExecutorService worker = Executors.newSingleThreadExecutor(r -> {
    Thread t = new Thread(r, "jobs");
    t.setDaemon(true);
    return t;
  });
  private final Map<String, Job> byId = new ConcurrentHashMap<>();
  private final Deque<String> order = new ArrayDeque<>();

  record Publication(long id, int version, Job job) {}
  interface PublishWork {
    void run(List<Publication> batch) throws Exception;
  }

  private List<Publication> pending;

  private Job register(String label) {
    Job job = new Job(label);
    byId.put(job.id, job);
    order.addLast(job.id);
    trim();
    return job;
  }

  synchronized Job submit(String label, Work work) {
    pending = null; // A non-publish operation always separates two batches.
    Job job = register(label);
    worker.submit(() -> execute(List.of(new Publication(0, 0, job)), ignored -> work.run(job)));
    return job;
  }

  synchronized Job publish(long id, int version, String label, PublishWork work) {
    Job job = register(label);
    if (pending == null || pending.size() >= 64 || pending.stream().anyMatch(p -> p.id == id)) {
      var batch = new ArrayList<Publication>();
      pending = batch;
      worker.submit(() -> {
        long delay = job.created + 300 - System.currentTimeMillis();
        try {
          if (delay > 0) Thread.sleep(Math.min(delay, 300));
        } catch (InterruptedException ex) {
          Thread.currentThread().interrupt();
        }
        synchronized (Jobs.this) {
          if (pending == batch) pending = null;
        }
        execute(batch, work);
      });
    }
    pending.add(new Publication(id, version, job));
    return job;
  }

  private void execute(List<Publication> batch, PublishWork work) {
    for (Publication p : batch) p.job.state = "running";
    try {
      work.run(batch);
      for (Publication p : batch) if (p.job.error == null) p.job.state = "done";
    } catch (Http.Fail f) {
      for (Publication p : batch) if (p.job.error == null) p.job.fail(f);
    } catch (Throwable t) {
      Log.warn("job %s failed: %s", batch.getFirst().job.label, t);
      var failure = new Http.Fail(500, "server", "出了点问题：" + t.getClass().getSimpleName());
      for (Publication p : batch) if (p.job.error == null) p.job.fail(failure);
    } finally {
      for (Publication p : batch) {
        Job job = p.job;
        job.ended = System.currentTimeMillis();
        Log.info("job %s: %s%s", job.label, job.state, job.error == null ? "" : " (" + job.error + ")");
      }
      trim();
    }
  }

  private synchronized void trim() {
    // Keep a whole batch available for the next poll, including its first jobs.
    while (order.size() > 256) {
      long ended = byId.get(order.getFirst()).ended;
      if (ended == 0 || System.currentTimeMillis() - ended < 60_000) break;
      byId.remove(order.removeFirst());
    }
  }

  synchronized Map<String, Object> status(Job job) {
    var response = job.view();
    var queue = new ArrayList<Map<String, String>>();
    for (String id : order) {
      Job entry = byId.get(id);
      String state = entry.state;
      if ("running".equals(state) || "queued".equals(state))
        queue.add(Map.of("id", id, "label", entry.label, "state", state));
    }
    response.put("queue", queue);
    return response;
  }

  Job get(String id) {
    return id == null ? null : byId.get(id);
  }

  void close() {
    worker.shutdownNow();
  }
}
