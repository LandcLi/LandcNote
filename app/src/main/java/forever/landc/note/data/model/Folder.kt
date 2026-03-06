package forever.landc.note.data.model

import androidx.room.Entity
import androidx.room.PrimaryKey
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

@Entity(tableName = "folders")
data class Folder(
    @PrimaryKey
    val id: String,
    val notebookId: String,
    val name: String,
    val parentId: String? = null,
    val createdAt: Instant,
    val updatedAt: Instant,
    val sortOrder: Int = 0,
    val isExpanded: Boolean = true
) {
    fun toLocalCreatedTime(): LocalDateTime = createdAt.toLocalDateTime(TimeZone.currentSystemDefault())
    fun toLocalUpdatedTime(): LocalDateTime = updatedAt.toLocalDateTime(TimeZone.currentSystemDefault())
}

data class FolderNode(
    val folder: Folder,
    val children: List<FolderNode> = emptyList(),
    val documents: List<Document> = emptyList(),
    val depth: Int = 0
)

sealed class ContentItem {
    abstract val id: String
    abstract val name: String
    abstract val depth: Int
    
    data class FolderItem(
        override val id: String,
        override val name: String,
        override val depth: Int,
        val folder: Folder,
        val hasChildren: Boolean,
        val isExpanded: Boolean
    ) : ContentItem()
    
    data class DocumentItem(
        override val id: String,
        override val name: String,
        override val depth: Int,
        val document: Document
    ) : ContentItem()
}
