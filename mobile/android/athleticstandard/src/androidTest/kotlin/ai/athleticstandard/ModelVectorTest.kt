package ai.athleticstandard

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Every recorded model vector, through the Android library, compared with the
 * desktop outcome in the fixture bundle (D333).
 */
@RunWith(AndroidJUnit4::class)
class ModelVectorTest {
    @Test
    fun everyModelVectorMatchesTheDesktop() = run("model-vectors")

    @Test
    fun everyCoachingRecordExampleMatchesTheDesktop() = run("coaching-records")

    private fun run(name: String) {
        val suite = FixtureBundle.suite(name)
        val cases = suite.getJSONArray("cases")
        val counts = suite.getJSONObject("counts")
        var run = 0
        var skipped = 0
        val failures = mutableListOf<String>()
        for (index in 0 until cases.length()) {
            val item = cases.getJSONObject(index)
            if (item.has("skip")) {
                skipped += 1
                continue
            }
            run += 1
            val schema = item.getString("schema")
            val name = item.getString("name")
            val input = item.getString("input_text").toByteArray(Charsets.UTF_8)
            val expectedIssues = item.getJSONArray("issues").let { list -> List(list.length()) { list.getString(it) } }
            val expectedOutput = if (item.isNull("output_text")) null else item.getString("output_text")
            try {
                val output = validate(schema, input)
                if (expectedIssues.isNotEmpty() || expectedOutput == null ||
                    !output.contentEquals(expectedOutput.toByteArray(Charsets.UTF_8))
                ) {
                    failures += "$schema / $name: accepted, expected $expectedIssues"
                }
            } catch (error: AthleticStandardException) {
                val issues = error.issues.map(FixtureBundle::text)
                if (error.code != "invalid" || issues != expectedIssues) {
                    failures += "$schema / $name: ${error.code} $issues, expected $expectedIssues"
                }
            }
        }
        Log.i("AthleticStandard", "$name: $run run, $skipped skipped, ${failures.size} failed")
        assertEquals(counts.getInt("run"), run)
        assertEquals(counts.getInt("skipped"), skipped)
        assertEquals(counts.getInt("cases"), cases.length())
        assertTrue(failures.take(20).joinToString("\n"), failures.isEmpty())
    }
}
