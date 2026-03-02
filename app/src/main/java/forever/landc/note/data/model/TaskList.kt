package forever.landc.note.data.model

import androidx.room.Entity
import androidx.room.PrimaryKey
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

@Entity(tableName = "task_lists")
data class TaskList(
    @PrimaryKey
    val id: String,
    val name: String,
    val color: String = "#4CAF50",
    val createdAt: Instant,
    val sortOrder: Int = 0,
    val isDefault: Boolean = false
) {
    fun toLocalCreatedTime(): LocalDateTime = createdAt.toLocalDateTime(TimeZone.currentSystemDefault())
}
