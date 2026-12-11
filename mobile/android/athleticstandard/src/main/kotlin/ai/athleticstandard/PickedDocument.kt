package ai.athleticstandard

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.security.MessageDigest
import java.util.UUID

/** Where to keep a working file (D328). */
object FileLocationAdvice {
    /** The wording the guide suggests showing next to the file picker. */
    const val RECOMMENDATION =
        "We recommend keeping your working file on this device. Editing the same file on two devices through iCloud Drive can cause sync conflicts."

    /** A folder in the app's own storage for working files. Files here open in place. */
    fun localFolder(context: Context): File =
        File(context.filesDir, "athleticstandard").apply { mkdirs() }
}

/**
 * The picked document changed after it was copied, so saving would replace someone
 * else's edits. The local edits are still in the working copy. Save a copy instead, or
 * open the document again.
 */
class DocumentChangedElsewhereException(val documentUri: Uri) :
    Exception("The document changed since it was opened. Your edits are kept on this device; save a copy instead.")

/**
 * A `.ath.sqlite` document the person picked through the system file picker, worked on
 * through a private copy (D328).
 *
 * Opening copies the document's bytes, through its content URI, into a working folder
 * and records their SHA-256. Edits commit to the working copy through [database].
 * [save] writes a verified single-file copy of the database and replaces the document
 * only if the document still has the recorded content. A failed save keeps every local
 * edit; call [save] again when the provider is reachable, or [saveCopy].
 *
 * Take a persistable permission for the URI (`takePersistableUriPermission`) to keep
 * access after a restart. Files in the app's own folders do not need this class: open
 * them in place with `Database.open`.
 */
class PickedDocument private constructor(
    private val resolver: ContentResolver,
    val documentUri: Uri,
    val workingFile: File,
    val database: Database,
    documentDigest: String,
    savedRevision: ULong,
) : AutoCloseable {
    /** The SHA-256 of the document's content when it was copied or last saved. */
    var documentDigest: String = documentDigest
        private set

    /** The database revision the document last received. */
    var savedRevision: ULong = savedRevision
        private set

    /**
     * What an app keeps to resume after it restarts. Store it with the app's settings,
     * never inside an athlete file.
     */
    data class State(
        val documentUri: String,
        val workingPath: String,
        val documentDigest: String,
        val savedRevision: ULong,
    )

    val state: State
        get() = State(documentUri.toString(), workingFile.path, documentDigest, savedRevision)

    /** True when the working copy has commits the document has not received. */
    fun hasUnsavedEdits(): Boolean = database.info().databaseRevision != savedRevision

    /**
     * Save the working copy back to the picked document.
     *
     * Throws [DocumentChangedElsewhereException] when the document's content is no
     * longer the content this copy started from. Any other exception means the provider
     * could not be written. In both cases the local edits stay in the working copy.
     */
    @Synchronized
    fun save(): SavedCopy {
        val snapshot = File(workingFile.parentFile, "${UUID.randomUUID()}.save.ath.sqlite")
        try {
            val saved = database.saveCopy(snapshot.canonicalPath)
            val current = resolver.openInputStream(documentUri)?.use(::digest)
                ?: throw java.io.FileNotFoundException("cannot read $documentUri")
            if (current != documentDigest) throw DocumentChangedElsewhereException(documentUri)
            write(documentUri, snapshot)
            documentDigest = saved.sha256
            savedRevision = saved.databaseRevision
            return saved
        } finally {
            snapshot.delete()
        }
    }

    /**
     * Write a verified copy to a new document, such as one the person named with
     * `ACTION_CREATE_DOCUMENT`. The picked document is not changed.
     */
    fun saveCopy(target: Uri): SavedCopy {
        val snapshot = File(workingFile.parentFile, "${UUID.randomUUID()}.copy.ath.sqlite")
        try {
            val saved = database.saveCopy(snapshot.canonicalPath)
            write(target, snapshot)
            return saved
        } finally {
            snapshot.delete()
        }
    }

    /** Close the database and remove the working copy. Unsaved edits are lost, so save first. */
    fun close(removingWorkingCopy: Boolean) {
        database.close()
        if (removingWorkingCopy) {
            for (suffix in listOf("", "-wal", "-shm")) File(workingFile.path + suffix).delete()
        }
    }

    override fun close() = close(removingWorkingCopy = true)

    private fun write(uri: Uri, snapshot: File) {
        // "wt" truncates the document before writing, so a shorter database leaves no tail.
        val descriptor = resolver.openFileDescriptor(uri, "wt")
            ?: throw java.io.FileNotFoundException("cannot write $uri")
        descriptor.use {
            FileOutputStream(it.fileDescriptor).use { output ->
                snapshot.inputStream().use { input -> input.copyTo(output) }
                output.flush()
                output.fd.sync()
            }
        }
    }

    companion object {
        /** Copy the picked document into [workingFolder] and open the copy. */
        @JvmStatic
        @JvmOverloads
        fun open(
            context: Context,
            documentUri: Uri,
            workingFolder: File = File(FileLocationAdvice.localFolder(context), "working"),
            readOnly: Boolean = false,
        ): PickedDocument {
            val resolver = context.contentResolver
            workingFolder.mkdirs()
            val workingFile = File(workingFolder.canonicalFile, "${UUID.randomUUID()}.ath.sqlite")
            val digest = MessageDigest.getInstance("SHA-256")
            val input = resolver.openInputStream(documentUri)
                ?: throw java.io.FileNotFoundException("cannot read $documentUri")
            input.use { source ->
                FileOutputStream(workingFile).use { output ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        val read = source.read(buffer)
                        if (read < 0) break
                        digest.update(buffer, 0, read)
                        output.write(buffer, 0, read)
                    }
                    output.fd.sync()
                }
            }
            val database = Database.open(workingFile.path, OpenDatabaseOptions(readOnly, false, null))
            return PickedDocument(
                resolver, documentUri, workingFile, database, hex(digest.digest()), database.info().databaseRevision,
            )
        }

        /** Open the working copy again from a saved [State], with its unsaved edits. */
        @JvmStatic
        @JvmOverloads
        fun resume(context: Context, state: State, readOnly: Boolean = false): PickedDocument {
            val database = Database.open(state.workingPath, OpenDatabaseOptions(readOnly, false, null))
            return PickedDocument(
                context.contentResolver, Uri.parse(state.documentUri), File(state.workingPath), database,
                state.documentDigest, state.savedRevision,
            )
        }

        internal fun digest(input: InputStream): String {
            val digest = MessageDigest.getInstance("SHA-256")
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                digest.update(buffer, 0, read)
            }
            return hex(digest.digest())
        }

        private fun hex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }
    }
}
