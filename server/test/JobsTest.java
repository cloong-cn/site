package blog.server;

import java.util.List;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public class JobsTest {
  public static void main(String[] args) throws Exception {
    var jobs = new Jobs();
    var started = new CountDownLatch(1);
    var release = new CountDownLatch(1);
    try {
      var first = jobs.submit("first", job -> {
        started.countDown();
        release.await();
      });
      assert started.await(3, TimeUnit.SECONDS);
      Jobs.Job last = first;
      for (int i = 0; i < 55; i++) last = jobs.submit("item " + i, job -> {});
      var queue = (List<?>) jobs.status(last).get("queue");
      assert jobs.get(first.id) == first;
      assert queue.size() == 56;
      assert ((Map<?, ?>) queue.getFirst()).get("state").equals("running");
      for (int i = 1; i < queue.size(); i++) {
        var row = (Map<?, ?>) queue.get(i);
        assert row.get("label").equals("item " + (i - 1));
        assert row.get("state").equals("queued");
      }
    } finally {
      release.countDown();
      jobs.close();
    }
  }
}
