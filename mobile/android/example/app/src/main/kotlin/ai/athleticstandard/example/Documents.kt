// A file the person picked from another location, such as Google Drive. The
// Android guide shows the `guide:` region.

package ai.athleticstandard.example

import ai.athleticstandard.DocumentChangedElsewhereException
import ai.athleticstandard.PickedDocument
import android.content.Context
import android.net.Uri

object Documents {
    // guide: picked-document
    /**
     * Add a reading to a file the person picked, then save it back. The library edits
     * a private copy, and saves only if nobody changed the file meanwhile. Take a
     * persistable permission for [uri] first.
     */
    fun addReading(context: Context, uri: Uri, milliseconds: Double): String =
        PickedDocument.open(context, uri).use { picked ->
            val sourceId = Records.sourceId(picked.database, Records.strap)
            Records.addReading(picked.database, sourceId, milliseconds, Clock.now())
            try {
                picked.save()
                "Saved to $uri."
            } catch (error: DocumentChangedElsewhereException) {
                // Keep the person's edit: offer to save it as a new file instead.
                "$uri changed on another device. Your reading is kept on this device."
            }
        }
    // end guide
}
