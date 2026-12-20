package blog.server;

import java.util.List;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public class JobsTest {
  public static void main(String[] args) throws Exception {
    var batches = new Jobs();
    var calls = new java.util.ArrayList<String>();
    var gate = new CountDownLatch(1);
    var done = new CountDownLatch(1);
    try {
      batches.submit("hold", job -> gate.await());
      Jobs.PublishWork publish = group -> {
        calls.add(group.stream().map(p -> Long.toString(p.id())).toList().toString());
        for (var p : group) p.job().result.put("url", "/blog/" + p.id());
      };
      var one = batches.publish(1, 1, "one", publish);
      var two = batches.publish(2, 1, "two", publish);
      batches.publish(2, 2, "updated", publish);
      batches.submit("withdraw", job -> calls.add("withdraw"));
      batches.publish(3, 1, "three", publish);
      batches.submit("end", job -> done.countDown());
      gate.countDown();
      assert done.await(5, TimeUnit.SECONDS);
      assert calls.equals(List.of("[1, 2]", "[2]", "withdraw", "[3]")) : calls;
      assert one.result.get("url").equals("/blog/1");
      assert two.result.get("url").equals("/blog/2");
    } finally {
      gate.countDown();
      batches.close();
    }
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
