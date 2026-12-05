package ai.athleticstandard

import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject

/**
 * The desktop fixture bundle (D333), packaged as test assets from the folder that
 * `mobile/tests/fixtures.rs` wrote.
 */
object FixtureBundle {
    fun suite(name: String): JSONObject {
        val assets = InstrumentationRegistry.getInstrumentation().context.assets
        val text = assets.open("$name.json").use { it.readBytes().decodeToString() }
        return JSONObject(text)
    }

    /** One issue as the bundle prints it: `[path] code message`. */
    fun text(issue: ValidationIssue): String {
        val path = issue.path.joinToString(".") { segment ->
            when (segment) {
                is PathSegment.Field -> segment.name
                is PathSegment.Position -> segment.index.toString()
            }
        }
        return "[$path] ${issue.code} ${issue.message}"
    }
}
