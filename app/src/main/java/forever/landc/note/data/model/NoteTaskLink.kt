package forever.landc.note.data.model

import androidx.room.Entity
import androidx.room.ForeignKey
import androidx.room.Index
import androidx.room.PrimaryKey
import kotlinx.datetime.Instant

@Entity(
    tableName = "note_task_links",
    foreignKeys = [
        ForeignKey(
            entity = Document::class,
            parentColumns = ["id"],
            childColumns = ["documentId"],
            onDelete = ForeignKey.CASCADE
        ),
        ForeignKey(
            entity = Task::class,
            parentColumns = ["id"],
            childColumns = ["taskId"],
            onDelete = ForeignKey.CASCADE
        )
    ],
    indices = [Index("documentId"), Index("taskId"), Index(value = ["documentId", "taskId"], unique = true)]
)
data class NoteTaskLink(
    @PrimaryKey
    val id: String,
    val documentId: String,
    val taskId: String,
    val createdAt: Instant,
    val note: String = ""
)

data class LinkedTask(
    val task: Task,
    val linkNote: String
)

data class LinkedNote(
    val document: Document,
    val linkNote: String
)
