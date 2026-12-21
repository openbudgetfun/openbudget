package app.openbudget.purchases

import java.io.IOException
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.nio.file.DirectoryIteratorException
import java.nio.file.FileAlreadyExistsException
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.NoSuchFileException
import java.nio.file.Path
import java.nio.file.StandardOpenOption.CREATE_NEW
import java.nio.file.StandardOpenOption.READ
import java.nio.file.StandardOpenOption.WRITE
import java.nio.file.attribute.BasicFileAttributes
import java.nio.file.attribute.PosixFilePermissions
import java.security.MessageDigest
import java.util.UUID

/** All operations run inside PurchaseSession's exclusive region. */
internal class PendingPurchases(
    private val directory: () -> Path,
    private val syncDirectory: (Path) -> Unit,
) {
    class Claim(
        val account: String,
        val attempt: String,
        val product: String,
    ) {
        fun matches(products: Set<String>): Boolean = products.any { digest("product:$account", it) == product }
    }

    private fun root(): Path {
        val path = directory()
        if (!path.isAbsolute || !Files.isDirectory(path, NOFOLLOW_LINKS)) throw IOException()
        return path
    }

    private fun path(
        root: Path,
        account: String,
    ) = root.resolve("purchase-v1-$account")

    fun pending(user: String): Claim? = read(root(), digest("account", user))

    // Android shares noBackupFilesDir with other features. Validate the entire
    // purchase namespace, including torn entries alongside a valid claim.
    fun hasPendingPurchases(): Boolean {
        val root = root()
        var found = false
        try {
            Files.newDirectoryStream(root).use { entries ->
                for (entry in entries) {
                    val name = entry.fileName.toString()
                    if (!name.startsWith("purchase-")) continue
                    if (!filename.matches(name) || read(root, name.takeLast(64)) == null) throw IOException()
                    found = true
                }
            }
        } catch (_: DirectoryIteratorException) {
            throw IOException()
        }
        return found
    }

    private fun read(
        root: Path,
        account: String,
    ): Claim? {
        val path = path(root, account)
        val attributes =
            try {
                Files.readAttributes(path, BasicFileAttributes::class.java, NOFOLLOW_LINKS)
            } catch (_: NoSuchFileException) {
                if (!Files.isDirectory(root, NOFOLLOW_LINKS)) throw IOException()
                return null
            }
        if (!attributes.isRegularFile || attributes.size() != SIZE.toLong()) throw IOException()
        return FileChannel.open(path, READ, NOFOLLOW_LINKS).use {
            if (it.size() != SIZE.toLong()) throw IOException()
            val data = ByteBuffer.allocate(SIZE)
            while (data.hasRemaining()) {
                if (it.read(data) <= 0) throw IOException()
            }
            val text = String(data.array(), Charsets.US_ASCII)
            if (!format.matches(text)) throw IOException()
            Claim(account, text.take(36), text.takeLast(64))
        }
    }

    fun reserve(
        user: String,
        product: String,
    ): Claim {
        if (user.isBlank() || product.isBlank()) throw IOException()
        val root = root()
        val account = digest("account", user)
        val claim = Claim(account, UUID.randomUUID().toString(), digest("product:$account", product))
        val data = ByteBuffer.wrap("${claim.attempt}:${claim.product}".toByteArray(Charsets.US_ASCII))
        val privateFile = PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rw-------"))
        // An interrupted or corrupt file also blocks a charge. Never replace it.
        val file =
            try {
                FileChannel.open(path(root, account), setOf(CREATE_NEW, WRITE, NOFOLLOW_LINKS), privateFile)
            } catch (_: FileAlreadyExistsException) {
                throw PurchaseSession.Busy()
            }
        file.use {
            while (data.hasRemaining()) {
                if (it.write(data) <= 0) throw IOException()
            }
            it.force(true)
        }
        syncDirectory(root)
        verify(root, claim)
        return claim
    }

    private fun verify(
        root: Path,
        claim: Claim,
    ) {
        val saved = read(root, claim.account) ?: throw IOException()
        if (saved.attempt != claim.attempt || saved.product != claim.product) throw IOException()
    }

    fun settle(claim: Claim) {
        val root = root()
        verify(root, claim)
        Files.delete(path(root, claim.account))
        syncDirectory(root)
    }

    private companion object {
        const val SIZE = 36 + 1 + 64
        val filename = Regex("purchase-v1-[0-9a-f]{64}")
        val format = Regex("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}:[0-9a-f]{64}")

        fun digest(
            domain: String,
            value: String,
        ): String =
            MessageDigest
                .getInstance("SHA-256")
                .digest("openbudget.purchase.v1:$domain\u0000$value".toByteArray(Charsets.UTF_8))
                .joinToString("") { (it.toInt() and 0xff).toString(16).padStart(2, '0') }
    }
}
