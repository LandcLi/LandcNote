package forever.landc.note.data.model

data class SearchResult(
    val id: String,
    val type: SearchResultType,
    val title: String,
    val preview: String,
    val updatedAt: kotlinx.datetime.Instant
)

enum class SearchResultType {
    NOTE,
    TASK
}
