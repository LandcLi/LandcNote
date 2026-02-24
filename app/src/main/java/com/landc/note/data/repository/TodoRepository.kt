package com.landc.note.data.repository

import com.landc.note.data.model.Priority
import com.landc.note.data.model.Task
import com.landc.note.data.model.TaskList
import com.landc.note.data.storage.TaskDao
import com.landc.note.data.storage.TaskListDao
import kotlinx.coroutines.flow.Flow
import kotlinx.datetime.Clock
import kotlinx.datetime.Instant
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class TodoRepository @Inject constructor(
    private val taskListDao: TaskListDao,
    private val taskDao: TaskDao
) {
    fun getAllTaskLists(): Flow<List<TaskList>> = taskListDao.getAll()
    
    fun getTaskListById(id: String): Flow<TaskList?> = taskListDao.getByIdFlow(id)
    
    suspend fun getTaskListByIdSuspend(id: String): TaskList? = taskListDao.getById(id)
    
    suspend fun getDefaultTaskList(): TaskList? = taskListDao.getDefault()
    
    fun getTasksByList(listId: String): Flow<List<Task>> = taskDao.getByList(listId)
    
    fun getAllTasks(): Flow<List<Task>> = taskDao.getAll()
    
    fun getActiveTasks(): Flow<List<Task>> = taskDao.getActive()
    
    fun getCompletedTasks(): Flow<List<Task>> = taskDao.getCompleted()
    
    fun getScheduledTasks(): Flow<List<Task>> = taskDao.getScheduled()
    
    fun getDueTodayTasks(): Flow<List<Task>> = taskDao.getDueToday()
    
    fun getTaskById(id: String): Flow<Task?> = taskDao.getByIdFlow(id)
    
    suspend fun getTaskByIdSuspend(id: String): Task? = taskDao.getById(id)
    
    fun searchTasks(query: String): Flow<List<Task>> = taskDao.search(query)
    
    fun getTasksByPriority(priority: Priority): Flow<List<Task>> = 
        taskDao.getByPriority(priority.value)
    
    fun getTaskCount(listId: String): Flow<Int> = taskDao.getCountByList(listId)
    
    fun getActiveTaskCount(listId: String): Flow<Int> = taskDao.getActiveCountByList(listId)
    
    suspend fun createTaskList(
        name: String,
        color: String = "#4CAF50",
        isDefault: Boolean = false
    ): TaskList {
        val now = Clock.System.now()
        val count = taskListDao.getCount()
        val taskList = TaskList(
            id = UUID.randomUUID().toString(),
            name = name,
            color = color,
            createdAt = now,
            sortOrder = count,
            isDefault = isDefault
        )
        taskListDao.insert(taskList)
        return taskList
    }
    
    suspend fun updateTaskList(taskList: TaskList) {
        taskListDao.update(taskList)
    }
    
    suspend fun deleteTaskList(taskList: TaskList) {
        taskDao.deleteByList(taskList.id)
        taskListDao.delete(taskList)
    }
    
    suspend fun createTask(
        listId: String,
        title: String,
        description: String = "",
        dueDate: Instant? = null,
        reminderTime: Instant? = null,
        priority: Priority = Priority.NONE
    ): Task {
        val now = Clock.System.now()
        val task = Task(
            id = UUID.randomUUID().toString(),
            listId = listId,
            title = title,
            description = description,
            dueDate = dueDate,
            reminderTime = reminderTime,
            priority = priority.value,
            createdAt = now,
            updatedAt = now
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
            completedAt = if (!task.isCompleted) now else null
        )
    }
    
    suspend fun setTaskCompletion(taskId: String, completed: Boolean) {
        val now = Clock.System.now()
        taskDao.updateCompletionStatus(
            taskId = taskId,
            completed = completed,
            completedAt = if (completed) now else null
        )
    }
    
    suspend fun ensureDefaultTaskList(): TaskList {
        return taskListDao.getDefault() ?: createTaskList(
            name = "默认",
            color = "#4CAF50",
            isDefault = true
        )
    }
}
