import Foundation

/// An app's own values on a record, read and written with the app's own `Codable`
/// types (D329).
///
/// An extension is stored on a record under a key the app owns: its domain name
/// written backwards, then a name, such as `com.example.myapp/notes`. The library
/// checks the key and the format's limits for extensions when a value is set, and
/// again when the record is written. The app's type decides what the value holds.
///
/// ```swift
/// struct Notes: Codable { var mood: String }
///
/// var record = NewRecord(data: data, changedBy: .athlete)
/// try record.setExtension(Notes(mood: "rested"), forKey: "com.example.myapp/notes")
///
/// let notes = try current.extensionValue(Notes.self, forKey: "com.example.myapp/notes")
/// ```
public enum RecordExtensions {
    /// The value stored under `key`, decoded as `type`, or `nil` when the key is
    /// absent. Throws `AthleticStandardError.invalid` for a key that is not an
    /// extension key, and the decoder's error when the value does not fit `type`.
    public static func value<T: Decodable>(
        _ type: T.Type, forKey key: String, in extensions: JsonObject?, decoder: JSONDecoder = JSONDecoder()
    ) throws -> T? {
        guard let text = try extensionJson(extensions: extensions, key: key) else { return nil }
        return try decoder.decode(T.self, from: Data(text.utf8))
    }

    /// `extensions` with `value` stored under `key`. Other keys keep their values
    /// and order. Throws `AthleticStandardError.invalid` when the key or the result
    /// breaks the format's rules for extensions.
    public static func setting<T: Encodable>(
        _ value: T, forKey key: String, in extensions: JsonObject?, encoder: JSONEncoder = JSONEncoder()
    ) throws -> JsonObject {
        let text = String(decoding: try encoder.encode(value), as: UTF8.self)
        return try withExtensionJson(extensions: extensions, key: key, value: text)
    }
}

extension CurrentRecord {
    /// The app's value stored under `key` on this record, or `nil` when the key is
    /// absent. See `RecordExtensions`.
    public func extensionValue<T: Decodable>(_ type: T.Type, forKey key: String) throws -> T? {
        try RecordExtensions.value(type, forKey: key, in: extensions)
    }
}

extension RecordRevision {
    /// The app's value stored under `key` on this revision, or `nil` when the key is
    /// absent. See `RecordExtensions`.
    public func extensionValue<T: Decodable>(_ type: T.Type, forKey key: String) throws -> T? {
        try RecordExtensions.value(type, forKey: key, in: extensions)
    }
}

extension NewRecord {
    /// Store the app's `value` under `key` on the record to be written. See
    /// `RecordExtensions`.
    public mutating func setExtension<T: Encodable>(_ value: T, forKey key: String) throws {
        extensions = try RecordExtensions.setting(value, forKey: key, in: extensions)
    }
}

extension RecordCorrection {
    /// Store the app's `value` under `key` on the corrected record. Start from the
    /// current record's extensions to keep its other keys. A correction without
    /// extensions keeps the record's extensions as they are. See `RecordExtensions`.
    public mutating func setExtension<T: Encodable>(_ value: T, forKey key: String) throws {
        extensions = try RecordExtensions.setting(value, forKey: key, in: extensions)
    }
}
