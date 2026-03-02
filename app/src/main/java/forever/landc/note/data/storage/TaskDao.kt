package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.Task
import kotlinx.coroutines.flow.Flow

@Dao
interface TaskDao {
    @Query("SELECT * FROM tasks WHERE listId = :listId ORDER BY sortOrder ASC, dueDate ASC, priority DESC")
    fun getByList(listId: String): Flow<List<Task>>
    
    @Query("SELECT * FROM tasks WHERE id = :id")
    suspend fun getById(id: String): Task?
    
    @Query("SELECT * FROM tasks WHERE id = :id")
    fun getByIdFlow(id: String): Flow<Task?>
    
    @Query("SELECT * FROM tasks ORDER BY updatedAt DESC")
    fun getAll(): Flow<List<Task>>
    
    @Query("SELECT * FROM tasks ORDER BY updatedAt DESC")
    suspend fun getAllList(): List<Task>
    
    @Query("SELECT * FROM tasks WHERE isCompleted = 0 ORDER BY dueDate ASC, priority DESC")
    fun getActive(): Flow<List<Task>>
    
    @Query("SELECT * FROM tasks WHERE isCompleted = 1 ORDER BY completedAt DESC")
    fun getCompleted(): Flow<List<Task>>
    
    @Query("SELECT * FROM tasks WHERE dueDate IS NOT NULL AND isCompleted = 0 ORDER BY dueDate ASC")
    fun getScheduled(): Flow<List<Task>>
    
    @Query("SELECT * FROM tasks WHERE date(dueDate / 1000, 'unixepoch') = date('now') AND isCompleted = 0")
    fun getDueToday(): Flow<List<Task>>
    
    @Query("SELECT * FROM tasks WHERE (title LIKE '%' || :query || '%' OR description LIKE '%' || :query || '%')")
    fun search(query: String): Flow<List<Task>>
    
    @Query("SELECT * FROM tasks WHERE priority = :priorityValue AND isCompleted = 0")
    fun getByPriority(priorityValue: Int): Flow<List<Task>>
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(task: Task)
    
    @Update
    suspend fun update(task: Task)
    
    @Delete
    suspend fun delete(task: Task)
    
    @Query("DELETE FROM tasks WHERE listId = :listId")
    suspend fun deleteByList(listId: String)
    
    @Query("UPDATE tasks SET isCompleted = :completed, completedAt = :completedAtMillis WHERE id = :taskId")
    suspend fun updateCompletionStatus(taskId: String, completed: Boolean, completedAtMillis: Long?)
    
    @Query("SELECT COUNT(*) FROM tasks WHERE listId = :listId")
    fun getCountByList(listId: String): Flow<Int>
    
    @Query("SELECT COUNT(*) FROM tasks WHERE listId = :listId AND isCompleted = 0")
    fun getActiveCountByList(listId: String): Flow<Int>
    
    @Query("SELECT MAX(sortOrder) FROM tasks WHERE listId = :listId")
    suspend fun getMaxSortOrderByList(listId: String): Int?
}
