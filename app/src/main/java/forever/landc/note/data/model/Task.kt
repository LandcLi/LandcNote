package forever.landc.note.data.model

import androidx.room.Entity
import androidx.room.ForeignKey
import androidx.room.Index
import androidx.room.PrimaryKey
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime

enum class Priority(val value: Int) {
    NONE(0),
    LOW(1),
    MEDIUM(2),
    HIGH(3);

    companion object {
        fun fromValue(value: Int): Priority = entries.find { it.value == value } ?: NONE
    }
}

@Entity(
    tableName = "tasks",
    foreignKeys = [
        ForeignKey(
            entity = TaskList::class,
            parentColumns = ["id"],
            childColumns = ["listId"],
            onDelete = ForeignKey.CASCADE
        ),
        ForeignKey(
            entity = Task::class,
            parentColumns = ["id"],
            childColumns = ["parentId"],
            onDelete = ForeignKey.CASCADE
        )
    ],
    indices = [Index("listId"), Index("parentId"), Index("dueDate"), Index("isCompleted")]
)
data class Task(
    @PrimaryKey
    val id: String,
    val listId: String,
    val parentId: String? = null,
    val title: String,
    val description: String = "",
    val dueDate: Instant? = null,
    val reminderTime: Instant? = null,
    val priority: Int = Priority.NONE.value,
    val isCompleted: Boolean = false,
    val completedAt: Instant? = null,
    val createdAt: Instant,
    val updatedAt: Instant,
    val sortOrder: Int = 0
) {
    fun toPriorityEnum(): Priority = Priority.fromValue(priority)

    fun toLocalDueDate(): LocalDateTime? = dueDate?.toLocalDateTime(TimeZone.currentSystemDefault())

    fun toLocalCreatedTime(): LocalDateTime = createdAt.toLocalDateTime(TimeZone.currentSystemDefault())

    fun toLocalUpdatedTime(): LocalDateTime = updatedAt.toLocalDateTime(TimeZone.currentSystemDefault())

    fun isOverdue(): Boolean {
        if (dueDate == null || isCompleted) return false
        return dueDate < Instant.Companion.fromEpochMilliseconds(
            kotlinx.datetime.Clock.System.now().toEpochMilliseconds()
        )
    }

    fun isDueToday(): Boolean {
        if (dueDate == null) return false
        val now = kotlinx.datetime.Clock.System.now()
        val today = now.toLocalDateTime(TimeZone.currentSystemDefault()).date
        val dueLocalDate = dueDate.toLocalDateTime(TimeZone.currentSystemDefault()).date
        return today == dueLocalDate
    }

    /**
     * 获取任务层级（0=根任务，1=子任务，2=孙任务）
     */
    fun getLevel(): Int {
        return when {
            parentId == null -> 0
            else -> 1
        }
    }
}

/**
 * 任务树节点，用于UI展示
 */
data class TaskTreeNode(
    val task: Task,
    val children: List<TaskTreeNode> = emptyList(),
    val level: Int = 0
) {
    /**
     * 计算完成进度（包含子任务）
     */
    fun calculateProgress(): Pair<Int, Int> {
        val total = 1 + children.sumOf { it.calculateProgress().second }
        val completed = (if (task.isCompleted) 1 else 0) + children.sumOf { it.calculateProgress().first }
        return completed to total
    }

    /**
     * 是否所有子任务都已完成
     */
    fun areAllChildrenCompleted(): Boolean {
        if (children.isEmpty()) return true
        return children.all { it.task.isCompleted && it.areAllChildrenCompleted() }
    }

    /**
     * 平展树结构为列表（用于LazyColumn）
     */
    fun flatten(): List<TaskTreeItem> {
        val result = mutableListOf<TaskTreeItem>()
        result.add(TaskTreeItem(task, level, children.isNotEmpty()))
        children.forEach { child ->
            result.addAll(child.flatten())
        }
        return result
    }
}

/**
 * 平展后的任务项，用于RecyclerView/LazyColumn展示
 */
data class TaskTreeItem(
    val task: Task,
    val level: Int,
    val hasChildren: Boolean
) {
    val isRootTask: Boolean get() = level == 0
    val canHaveChildren: Boolean get() = level < 2  // 最多3层，所以level 0和1可以有子任务
}
