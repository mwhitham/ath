package ai.athleticstandard

import ai.athleticstandard.core.CurrentRecord
import ai.athleticstandard.core.RecordRevision

// An app's own values on a record (D329). An extension is stored under a key the
// app owns: its domain name written backwards, then a name, such as
// `com.example.myapp/notes`. The value is JSON text; decode it with the app's
// own JSON library and type. The library checks the key and the format's
// limits for extensions when a value is set, and again when the record is
// written.

/**
 * The JSON text the app stored under [key] on this record, or null when the key is
 * absent. Throws [AthleticStandardException.Invalid] for a key that is not an
 * extension key.
 */
fun CurrentRecord.extension(key: String): String? = extensionJson(extensions, key)

/** The app's value under [key], decoded by [decode], or null when the key is absent. */
inline fun <T> CurrentRecord.extension(key: String, decode: (String) -> T): T? = extension(key)?.let(decode)

/** The JSON text the app stored under [key] on this revision, or null when the key is absent. */
fun RecordRevision.extension(key: String): String? = extensionJson(extensions, key)

/** The app's value under [key] on this revision, decoded by [decode], or null when absent. */
inline fun <T> RecordRevision.extension(key: String, decode: (String) -> T): T? = extension(key)?.let(decode)

/**
 * A copy of this record to write with [json], the app's value as JSON text, stored
 * under [key]. Other keys keep their values and order. Throws
 * [AthleticStandardException.Invalid] when the key or the result breaks the format's
 * rules for extensions.
 */
fun NewRecord.withExtension(key: String, json: String): NewRecord =
    copy(extensions = withExtensionJson(extensions, key, json))

/**
 * A copy of this correction with [json] stored under [key]. Start from the current
 * record's extensions to keep its other keys. A correction without extensions keeps
 * the record's extensions as they are.
 */
fun RecordCorrection.withExtension(key: String, json: String): RecordCorrection =
    copy(extensions = withExtensionJson(extensions, key, json))
