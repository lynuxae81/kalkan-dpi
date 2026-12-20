package io.kalkan.dpi.domain

/** Bypass list helpers. Matching itself happens in the Rust core (`dpi_core::bypass`). */
object BypassDomains {
    /** Connections to these hosts (and subdomains) skip desync by default. */
    val DEFAULTS: Set<String> = linkedSetOf(
        "gov.tr", "com.tr", "edu.tr",
        "google.com", "google.com.tr", "googleapis.com", "gstatic.com",
        "googleusercontent.com", "googlevideo.com", "youtube.com", "ytimg.com",
    )

    private val LABEL = Regex("^[a-z0-9_]([a-z0-9_-]{0,61}[a-z0-9_])?$")

    /**
     * Normalizes user input the same way the core does: lowercase, drops a leading `*.`/`.`,
     * a trailing `.` and a pasted `https://…/path`. Returns null when it is not a domain name.
     */
    fun normalize(input: String): String? {
        var d = input.trim().lowercase()
        d = d.substringAfter("://").substringBefore('/')
        d = d.removePrefix("*.").trimStart('.').trimEnd('.')
        if (d.isEmpty() || d.length > 253 || '.' !in d) return null
        return d.takeIf { name -> name.split('.').all { LABEL.matches(it) } }
    }
}
