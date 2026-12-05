package ai.athleticstandard

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * A picked document worked on through a private copy (D328). A file URI in a separate
 * folder stands in for a document from another provider.
 */
@RunWith(AndroidJUnit4::class)
class DocumentTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private fun pickedDocument(): File {
        val provider = StoreTest.folder()
        val document = File(provider, "Picked.ath.sqlite")
        val database = StoreTest.create(File(provider, "seed.ath.sqlite"))
        StoreTest.writeWorkout(database)
        database.saveCopy(document.path)
        database.closeDatabase()
        return document
    }

    @Test
    fun editSaveAndReopen() {
        val document = pickedDocument()
        val picked = PickedDocument.open(context, Uri.fromFile(document), StoreTest.folder())
        StoreTest.correctWorkout(picked.database, 1, "2026-01-02T04:30:05.678Z")
        assertTrue(picked.hasUnsavedEdits())
        val saved = picked.save()
        assertFalse(picked.hasUnsavedEdits())
        assertEquals(fileSha256(document.path), saved.sha256)
        picked.close()

        PickedDocument.open(context, Uri.fromFile(document), StoreTest.folder()).use { again ->
            assertEquals("2026-01-02T04:30:05.678Z", StoreTest.endAt(again.database))
        }
    }

    @Test
    fun aDocumentChangedElsewhereIsNotReplaced() {
        val document = pickedDocument()
        val picked = PickedDocument.open(context, Uri.fromFile(document), StoreTest.folder())
        StoreTest.correctWorkout(picked.database, 1, "2026-01-02T04:30:05.678Z")
        // Another device saves its own edit to the same document.
        PickedDocument.open(context, Uri.fromFile(document), StoreTest.folder()).use { other ->
            StoreTest.correctWorkout(other.database, 1, "2026-01-02T04:50:05.678Z")
            other.save()
        }
        try {
            picked.save()
            fail("a document changed elsewhere was replaced")
        } catch (expected: DocumentChangedElsewhereException) {
        }
        val check = Database.open(document.path, OpenDatabaseOptions(readOnly = true))
        assertEquals("2026-01-02T04:50:05.678Z", StoreTest.endAt(check))
        check.closeDatabase()
        assertEquals("2026-01-02T04:30:05.678Z", StoreTest.endAt(picked.database))
        val copy = File(StoreTest.folder(), "Copy.ath.sqlite").apply { createNewFile() }
        assertEquals(2uL, picked.saveCopy(Uri.fromFile(copy)).databaseRevision)
        picked.close()
    }

    @Test
    fun aFailedSaveKeepsTheLocalEdit() {
        val document = pickedDocument()
        val picked = PickedDocument.open(context, Uri.fromFile(document), StoreTest.folder())
        StoreTest.correctWorkout(picked.database, 1, "2026-01-02T04:30:05.678Z")
        // The provider stops accepting writes, as an offline provider does.
        assertTrue(document.setWritable(false))
        try {
            picked.save()
            fail("a read-only document was written")
        } catch (expected: java.io.IOException) {
        }
        assertTrue(picked.hasUnsavedEdits())
        assertEquals("2026-01-02T04:30:05.678Z", StoreTest.endAt(picked.database))
        assertTrue(document.setWritable(true))
        picked.save()
        assertFalse(picked.hasUnsavedEdits())
        picked.close()
    }
}
