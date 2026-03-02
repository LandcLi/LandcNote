package forever.landc.note.data.model

import androidx.room.Entity
import androidx.room.PrimaryKey
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

@Entity(tableName = "notebooks")
data class Notebook(
    @PrimaryKey
    val id: String,
    val name: String,
    val createdAt: Instant,
    val updatedAt: Instant,
    val color: String = "#2196F3",
    val sortOrder: Int = 0
) {
    fun toLocalCreatedTime(): LocalDateTime = createdAt.toLocalDateTime(TimeZone.currentSystemDefault())
    fun toLocalUpdatedTime(): LocalDateTime = updatedAt.toLocalDateTime(TimeZone.currentSystemDefault())
}
