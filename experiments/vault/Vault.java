import java.nio.*; import java.nio.channels.*; import java.nio.file.*; import java.util.*;
import java.security.*;
import org.cryptomator.cryptofs.*; import org.cryptomator.cryptolib.api.*;
import static java.nio.file.StandardOpenOption.*;

/** Fills a Cryptomator vault, or checks one after its writer was killed. Contents are made up. */
public class Vault {
  static byte[] content(int i) { byte[] b = new byte[300_000 + (i * 7919) % 2_000_000]; new Random(i).nextBytes(b); return b; }
  static void put(Path p, byte[] b) throws Exception {
    try (FileChannel c = FileChannel.open(p, CREATE_NEW, WRITE)) {
      ByteBuffer buf = ByteBuffer.wrap(b);
      while (buf.hasRemaining()) { buf.limit(Math.min(buf.capacity(), buf.position() + 65536)); c.write(buf); buf.limit(buf.capacity()); }
      c.force(true);
    }
  }
  public static void main(String[] a) throws Exception {
    Path vault = Path.of(a[1]);
    MasterkeyLoader key = id -> new Masterkey(new byte[64]);
    var props = CryptoFileSystemProperties.cryptoFileSystemProperties().withKeyLoader(key).build();
    if (!Files.exists(vault.resolve("vault.cryptomator"))) {
      Files.createDirectories(vault);
      CryptoFileSystemProvider.initialize(vault, props, java.net.URI.create("test:key"));
    }
    try (var fs = CryptoFileSystemProvider.newFileSystem(vault, props)) {
      Path dir = fs.getPath("/Medical"); Files.createDirectories(dir);
      boolean safe = a[2].equals("safe");
      int n = 0, damaged = 0, leftovers = 0;
      List<Path> bad = new ArrayList<>();
      try (var s = Files.newDirectoryStream(dir)) {
        for (Path p : s) {
          String name = p.getFileName().toString();
          if (name.endsWith(".part")) { leftovers++; bad.add(p); continue; }
          n++;
          byte[] want = content(Integer.parseInt(name.substring(0, name.indexOf('.'))));
          try { if (!Arrays.equals(want, Files.readAllBytes(p))) { damaged++; bad.add(p); } }
          catch (Exception e) { damaged++; bad.add(p); }
        }
      }
      for (Path p : bad) Files.delete(p);
      System.out.println("opened files=" + n + " damaged=" + damaged + " leftovers=" + leftovers);
      if (a[0].equals("check")) return;
      System.out.println("go"); System.out.flush();
      for (int i = 0; ; i++) {
        Path p = dir.resolve(i + ".pdf");
        if (Files.exists(p)) continue;
        if (safe) { Path t = dir.resolve(i + ".pdf.part"); put(t, content(i)); Files.move(t, p, StandardCopyOption.ATOMIC_MOVE); }
        else put(p, content(i));
      }
    }
  }
}
