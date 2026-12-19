package blog.server;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

/** Run from the project root. Uses an isolated database, media folder and a real image. */
public class ImportTest {
  public static void main(String[] args) throws Exception {
    if (!ImportTest.class.desiredAssertionStatus()) throw new IllegalStateException("Run with -ea");
    Site site = new Site(Files.createTempDirectory("blog-import-"));
    Files.createSymbolicLink(site.src, Path.of("").toAbsolutePath());
    String ref = "((20260101120000-abcdef1))";
    String name = "assets/测试 图(1).jpg";
    String linked = "20260101120000-abcdef2";
    String code = "~~~md\n![示例](" + name + ")\n" + ref + "\n((" + linked + "))\n~~~";
    String content = "# 导入测试\n\n![图](" + name + " \"图注\")\n"
        + "((" + linked + " '路线')) ((" + linked + ")) [别名](siyuan://blocks/" + linked + "?focus=1)\n"
        + "((20260101120000-abcdef1 \"参考资料\"))\n" + ref + "\n{{SELECT * FROM blocks}}\n\n" + code;
    Path zip = site.base.resolve("test.zip");
    try (ZipOutputStream out = new ZipOutputStream(Files.newOutputStream(zip))) {
      out.putNextEntry(new ZipEntry("example.md"));
      out.write(content.getBytes(StandardCharsets.UTF_8));
      out.putNextEntry(new ZipEntry(name));
      Files.copy(site.src.resolve("src/public/images/demo-1.jpg"), out);
    }
    Db.Pool db = new Db.Pool(new Sqlite.Settings(site.base.resolve("drafts.sqlite")), 2);
    try {
      Store store = new Store(db);
      store.save(0, 0, new Posts.Post("route", "路线图", "2026-02-01", List.of(), "", "", true,
          "目标", List.of("siyuanId: '" + linked + "'")), false, "import");
      Jobs.Job job = new Jobs.Job("import");
      Transfer.importFile(job, store, site, zip, "test.zip", Transfer.Mode.SKIP, false);
      var row = store.findBySlug("example");
      assert row != null : job.view();
      String body = store.current((Long) row.get("id")).post().body();
      assert body.startsWith("![图](/media/") && body.contains(" \"图注\")") : job.view();
      assert body.contains("[[route|路线]] [[route]] [[route|别名]]") : body;
      assert body.contains("参考资料\n" + ref + "\n{{SELECT") && body.endsWith(code) : body;
      assert job.result.get("report").toString().contains("块引用");
      System.out.println("ZIP import passed");
    } finally {
      db.close();
    }
  }
}
