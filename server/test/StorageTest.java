package blog.server;

import java.nio.file.Files;
import java.util.List;
import java.util.Map;

/** Integration test. An optional PostgreSQL properties file must point at an empty disposable schema. */
public class StorageTest {
  public static void main(String[] args) throws Exception {
    if (!StorageTest.class.desiredAssertionStatus()) throw new IllegalStateException("Run with -ea");
    Db.Settings config = args.length == 0
        ? new Sqlite.Settings(Files.createTempDirectory("blog-db-").resolve("test.sqlite"))
        : Props.load(java.nio.file.Path.of(args[0])).db("blog_admin");
    Db.Pool db = new Db.Pool(config, 3);
    try {
      Store s = new Store(db);
      if (!s.list(false).isEmpty() || s.site() != null || !new Albums(db).list().isEmpty())
        throw new IllegalStateException("Run against an empty test database");
      Posts.Post first = new Posts.Post("first", "思源", "2026-01-02", List.of("A","中文"), "", "", true,
          "((test)) $1 '", List.of("siyuanId: 20200101121212-123abc4"));
      long id = s.save(0, 0, first, false, "import").id();
      assert s.current(id).post().equals(first);
      assert s.list(false).getFirst().get("state").equals("draft");
      assert s.list(false).getFirst().get("siyuanId").equals("20200101121212-123abc4");
      assert s.list(false).getFirst().get("liveSlug") == null;
      assert s.findBySlug("first").get("id").equals(id);
      s.schedule(id, 1760000000123L);
      assert s.due().contains(id) && s.get(id).get("publishAt").equals(1760000000123L);
      s.markPublished(s.current(id));
      assert s.get(id).get("state").equals("published") && s.due().isEmpty();
      Posts.Post next = new Posts.Post("second", "修改", "2026-01-02", List.of(), "", "", false, "段落", List.of());
      s.save(id, 1, next, false, "save");
      assert s.get(id).get("state").equals("changed");
      assert s.published().getFirst().post().equals(first);
      assert s.list(false).getFirst().get("liveSlug").equals("first");
      assert !s.list(false).getFirst().containsKey("siyuanId");
      assert s.revisions(id).get(1).get("live").equals(true);
      assert s.revision((long)s.revisions(id).getFirst().get("id")).get("body").equals("段落");
      try { s.save(id, 1, first, false, "save"); throw new AssertionError("missed conflict"); }
      catch (Http.Fail conflict) { assert conflict.status == 409; }
      db.with(c -> c.query("INSERT INTO comment (post,author_name,content) VALUES ($1,$2,$3) RETURNING id","first","作者","测试"));
      try {
        db.tx(c -> {
          c.query("UPDATE comment SET post = $1", "bad");
          throw new IllegalStateException("rollback");
        });
      } catch (IllegalStateException e) { assert e.getMessage().equals("rollback"); }
      s.markPublished(s.current(id));
      assert s.current(id).aliases().contains("first");
      assert db.with(c -> c.query("SELECT post FROM comment WHERE post = $1", "second").size()) == 1;
      s.save(id, 2, first, false, "save");
      int revisions = s.revisions(id).size();
      s.save(id, 3, next, false, "save");
      assert s.revisions(id).size() == revisions;
      s.trash(id);
      assert s.current(id).deleted() && s.list(true).size() == 1;
      s.restore(id);
      assert !s.current(id).deleted();
      s.trash(id);
      assert s.purge(id) && s.revisions(id).isEmpty();
      assert s.saveSite(Map.of("name","Blog"), 0) > 0;
      assert s.site().get("data").equals(Map.of("name","Blog")) && !s.siteRevisions().isEmpty();
      Albums albums = new Albums(db);
      Map<String,Object> data = Map.of("title","旅途","photos",List.of(Map.of("path","one.png")));
      long album = albums.save(0,0,"test",true,data).id();
      assert albums.get(album).get("draft").equals(true);
      albums.save(album,1,"test",false,data);
      assert albums.list().getFirst().get("cover").equals("one.png");
      assert albums.published().size() == 1;
      s.allTexts();
      s.mediaUsers();
      assert albums.delete(album);
      s.sweep();
    } finally { db.close(); }
    Db.Pool reopened = new Db.Pool(config, 1);
    try { assert new Store(reopened).site() != null; } finally { reopened.close(); }
    System.out.println(config.label() + " OK");
  }
}
