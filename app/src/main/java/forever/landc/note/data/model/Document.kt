package forever.landc.note.data.model

import androidx.room.Entity
import androidx.room.ForeignKey
import androidx.room.Index
import androidx.room.PrimaryKey
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

@Entity(
    tableName = "documents",
    foreignKeys = [
        ForeignKey(
            entity = Notebook::class,
            parentColumns = ["id"],
            childColumns = ["notebookId"],
            onDelete = ForeignKey.CASCADE
        )
    ],
    indices = [Index("notebookId")]
)
data class Document(
    @PrimaryKey
    val id: String,
    val notebookId: String,
    val title: String,
    val content: String = "",
    val createdAt: Instant,
    val updatedAt: Instant,
    val isFavorite: Boolean = false,
    val isPinned: Boolean = false,
    val pinnedAt: Instant? = null,
    val sortOrder: Int = 0
) {
    fun toLocalCreatedTime(): LocalDateTime = createdAt.toLocalDateTime(TimeZone.currentSystemDefault())
    fun toLocalUpdatedTime(): LocalDateTime = updatedAt.toLocalDateTime(TimeZone.currentSystemDefault())
    
    fun getPreview(maxLength: Int = 100): String {
        val cleanContent = content.replace(Regex("<[^>]+>"), "")
            .replace(Regex("&nbsp;"), " ")
            .trim()
        return if (cleanContent.length > maxLength) {
            cleanContent.take(maxLength) + "..."
        } else {
            cleanContent
        }
    }
}
