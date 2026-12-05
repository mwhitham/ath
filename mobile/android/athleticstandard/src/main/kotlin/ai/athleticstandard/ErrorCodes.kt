package ai.athleticstandard

/**
 * The code a desktop caller sees for the same failure, such as `stale` or `invalid`
 * (D329). `malformed_json`, `unknown_shape`, and `closed` exist only in the phone
 * library.
 */
val AthleticStandardException.code: String
    get() = when (this) {
        is AthleticStandardException.MalformedJson -> "malformed_json"
        is AthleticStandardException.UnknownShape -> "unknown_shape"
        is AthleticStandardException.Invalid -> "invalid"
        is AthleticStandardException.NotFound -> "not_found"
        is AthleticStandardException.Stale -> "stale"
        is AthleticStandardException.Refused -> "refused"
        is AthleticStandardException.MigrationRequired -> "migration_required"
        is AthleticStandardException.Database -> "database"
        is AthleticStandardException.Io -> "io"
        is AthleticStandardException.Failed -> "error"
        is AthleticStandardException.Closed -> "closed"
    }

/** The desktop message, unchanged. */
val AthleticStandardException.detail: String
    get() = when (this) {
        is AthleticStandardException.MalformedJson -> detail
        is AthleticStandardException.UnknownShape -> detail
        is AthleticStandardException.Invalid -> detail
        is AthleticStandardException.NotFound -> detail
        is AthleticStandardException.Stale -> detail
        is AthleticStandardException.Refused -> detail
        is AthleticStandardException.MigrationRequired -> detail
        is AthleticStandardException.Database -> detail
        is AthleticStandardException.Io -> detail
        is AthleticStandardException.Failed -> detail
        is AthleticStandardException.Closed -> detail
    }

/** The validation issues of an `Invalid` failure, in the desktop order. */
val AthleticStandardException.issues: List<ValidationIssue>
    get() = (this as? AthleticStandardException.Invalid)?.issues ?: emptyList()
