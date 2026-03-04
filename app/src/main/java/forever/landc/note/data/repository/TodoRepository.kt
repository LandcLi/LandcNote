package forever.landc.note.data.repository

import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList
import forever.landc.note.data.storage.TaskDao
import forever.landc.note.data.storage.TaskListDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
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
    
    fun getTaskById(id: String): Flow<Task?> = taskDao.getByIdFlow(id)
    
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
    
    suspend fun createTask(
        listId: String,
        title: String,
        description: String = "",
        dueDate: kotlinx.datetime.Instant? = null,
        reminderTime: kotlinx.datetime.Instant? = null,
        priority: Int = 0
    ): Task {
        val now = Clock.System.now()
        val maxOrder = taskDao.getMaxSortOrderByList(listId) ?: 0
        val task = Task(
            id = java.util.UUID.randomUUID().toString(),
            listId = listId,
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
        taskDao.delete(task)
    }
    
    suspend fun toggleTaskCompletion(task: Task) {
        val now = Clock.System.now()
        taskDao.updateCompletionStatus(
            taskId = task.id,
            completed = !task.isCompleted,
            completedAtMillis = if (!task.isCompleted) now.toEpochMilliseconds() else null
        )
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
}
