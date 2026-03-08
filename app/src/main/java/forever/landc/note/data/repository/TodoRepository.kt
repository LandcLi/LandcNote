package forever.landc.note.data.repository

import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList
import forever.landc.note.data.model.TaskTreeNode
import forever.landc.note.data.storage.TaskDao
import forever.landc.note.data.storage.TaskListDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.datetime.Clock
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class TodoRepository @Inject constructor(
    private val taskDao: TaskDao,
    private val taskListDao: TaskListDao
) {
    fun getAllTaskLists(): Flow<List<TaskList>> = taskListDao.getAll()

    suspend fun getAllTaskListsList(): List<TaskList> = taskListDao.getAllList()

    fun getTaskListById(id: String): Flow<TaskList?> = taskListDao.getByIdFlow(id)

    fun getTasksByList(listId: String): Flow<List<Task>> = taskDao.getByList(listId)

    /**
     * 获取树状结构的任务列表
     */
    fun getTaskTreeByList(listId: String): Flow<List<TaskTreeNode>> {
        return taskDao.getByList(listId).map { tasks ->
            buildTaskTree(tasks)
        }
    }

    /**
     * 构建任务树
     */
    private fun buildTaskTree(tasks: List<Task>): List<TaskTreeNode> {
        val taskMap = tasks.associateBy { it.id }
        val childrenMap = tasks.filter { it.parentId != null }
            .groupBy { it.parentId!! }

        fun buildNode(task: Task, level: Int): TaskTreeNode {
            val children = childrenMap[task.id]?.map { buildNode(it, level + 1) } ?: emptyList()
            return TaskTreeNode(task, children, level)
        }

        return tasks
            .filter { it.parentId == null }
            .sortedWith(compareBy({ it.sortOrder }, { it.dueDate }))
            .map { buildNode(it, 0) }
    }

    /**
     * 获取任务的直接子任务
     */
    fun getChildren(parentId: String): Flow<List<Task>> = taskDao.getChildren(parentId)

    suspend fun getChildrenList(parentId: String): List<Task> = taskDao.getChildrenList(parentId)

    fun getTaskById(id: String): Flow<Task?> = taskDao.getByIdFlow(id)

    suspend fun getTaskByIdSync(id: String): Task? = taskDao.getById(id)

    fun getActiveTasks(): Flow<List<Task>> = taskDao.getActive()

    fun getAllTasks(): Flow<List<Task>> = taskDao.getAll()

    suspend fun getAllTasksList(): List<Task> = taskDao.getAllList()

    fun getCompletedTasks(): Flow<List<Task>> = taskDao.getCompleted()

    fun getScheduledTasks(): Flow<List<Task>> = taskDao.getScheduled()

    fun getTasksDueToday(): Flow<List<Task>> = taskDao.getDueToday()

    fun searchTasks(query: String): Flow<List<Task>> = taskDao.search(query)

    fun getTasksByPriority(priority: Int): Flow<List<Task>> = taskDao.getByPriority(priority)

    fun getTaskCountByList(listId: String): Flow<Int> = taskDao.getCountByList(listId)

    fun getActiveTaskCountByList(listId: String): Flow<Int> = taskDao.getActiveCountByList(listId)

    suspend fun createTaskList(
        name: String,
        color: String = "#4CAF50",
        isDefault: Boolean = false
    ): TaskList {
        val maxOrder = taskListDao.getMaxSortOrder() ?: 0
        val taskList = TaskList(
            id = java.util.UUID.randomUUID().toString(),
            name = name,
            color = color,
            createdAt = Clock.System.now(),
            sortOrder = maxOrder + 1,
            isDefault = isDefault
        )
        taskListDao.insert(taskList)
        return taskList
    }

    suspend fun updateTaskList(taskList: TaskList) {
        taskListDao.update(taskList.copy())
    }

    suspend fun deleteTaskList(taskList: TaskList) {
        taskListDao.delete(taskList)
        taskDao.deleteByList(taskList.id)
    }

    /**
     * 创建任务（支持子任务）
     */
    suspend fun createTask(
        listId: String,
        title: String,
        description: String = "",
        dueDate: kotlinx.datetime.Instant? = null,
        reminderTime: kotlinx.datetime.Instant? = null,
        priority: Int = 0,
        parentId: String? = null
    ): Task {
        val now = Clock.System.now()

        // 检查层级限制
        val level = if (parentId != null) {
            taskDao.getTaskLevel(parentId) + 1
        } else 0

        if (level > 2) {
            throw IllegalArgumentException("任务层级不能超过3层")
        }

        val maxOrder = if (parentId != null) {
            taskDao.getMaxSortOrderByParent(parentId)
        } else {
            taskDao.getMaxSortOrderByList(listId)
        } ?: 0

        val task = Task(
            id = java.util.UUID.randomUUID().toString(),
            listId = listId,
            parentId = parentId,
            title = title,
            description = description,
            dueDate = dueDate,
            reminderTime = reminderTime,
            priority = priority,
            isCompleted = false,
            completedAt = null,
            createdAt = now,
            updatedAt = now,
            sortOrder = maxOrder + 1
        )
        taskDao.insert(task)
        return task
    }

    suspend fun updateTask(task: Task) {
        taskDao.update(task.copy(updatedAt = Clock.System.now()))
    }

    suspend fun deleteTask(task: Task) {
        // 删除任务会自动级联删除子任务（通过外键约束）
        taskDao.delete(task)
    }

    suspend fun toggleTaskCompletion(task: Task) {
        val now = Clock.System.now()
        val newCompleted = !task.isCompleted

        // 如果标记为完成，同时完成所有子任务
        if (newCompleted) {
            completeTaskAndChildren(task.id, now.toEpochMilliseconds())
        } else {
            // 如果取消完成，同时取消所有子任务
            uncompleteTaskAndChildren(task.id)
        }
    }

    private suspend fun completeTaskAndChildren(taskId: String, completedAtMillis: Long) {
        taskDao.updateCompletionStatus(taskId, true, completedAtMillis)
        val children = taskDao.getChildrenList(taskId)
        children.forEach { child ->
            completeTaskAndChildren(child.id, completedAtMillis)
        }
    }

    private suspend fun uncompleteTaskAndChildren(taskId: String) {
        taskDao.updateCompletionStatus(taskId, false, null)
        val children = taskDao.getChildrenList(taskId)
        children.forEach { child ->
            uncompleteTaskAndChildren(child.id)
        }
    }

    suspend fun setTaskCompletion(taskId: String, completed: Boolean) {
        val now = Clock.System.now()
        taskDao.updateCompletionStatus(
            taskId = taskId,
            completed = completed,
            completedAtMillis = if (completed) now.toEpochMilliseconds() else null
        )
    }

    suspend fun getDefaultTaskList(): TaskList? = taskListDao.getDefault()

    suspend fun ensureDefaultTaskList(): TaskList {
        val default = taskListDao.getDefault()
        if (default != null) {
            return default
        }
        return createTaskList(
            name = "默认",
            color = "#4CAF50",
            isDefault = true
        )
    }

    /**
     * 检查任务是否可以添加子任务
     */
    suspend fun canAddChildTask(parentId: String): Boolean {
        val level = taskDao.getTaskLevel(parentId)
        return level < 2  // 最多3层，所以level 0和1可以有子任务
    }

    /**
     * 获取任务的层级
     */
    suspend fun getTaskLevel(taskId: String): Int {
        return taskDao.getTaskLevel(taskId)
    }
}
