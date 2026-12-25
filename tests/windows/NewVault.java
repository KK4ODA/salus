import java.net.URI;
import java.nio.file.*;
import java.security.SecureRandom;
import org.cryptomator.cryptofs.*;
import org.cryptomator.cryptolib.api.*;
import org.cryptomator.cryptolib.common.MasterkeyFileAccess;

/** Makes an empty vault that opens with a password: java NewVault FOLDER PASSWORD */
public class NewVault {
  public static void main(String[] a) throws Exception {
    Path vault = Files.createDirectories(Path.of(a[0]));
    var random = SecureRandom.getInstanceStrong();
    var access = new MasterkeyFileAccess(new byte[0], random);
    try (Masterkey key = Masterkey.generate(random)) {
      access.persist(key, vault.resolve("masterkey.cryptomator"), a[1]);
      MasterkeyLoader loader = id -> key.copy();
      var properties = CryptoFileSystemProperties.cryptoFileSystemProperties().withKeyLoader(loader).build();
      CryptoFileSystemProvider.initialize(vault, properties, URI.create("masterkeyfile:masterkey.cryptomator"));
    }
  }
}
