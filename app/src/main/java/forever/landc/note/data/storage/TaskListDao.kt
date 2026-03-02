package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.TaskList
import kotlinx.coroutines.flow.Flow

@Dao
interface TaskListDao {
    @Query("SELECT * FROM task_lists ORDER BY sortOrder ASC, createdAt DESC")
    fun getAll(): Flow<List<TaskList>>
    
    @Query("SELECT * FROM task_lists ORDER BY sortOrder ASC, createdAt DESC")
    suspend fun getAllList(): List<TaskList>
    
    @Query("SELECT * FROM task_lists WHERE id = :id")
    suspend fun getById(id: String): TaskList?
    
    @Query("SELECT * FROM task_lists WHERE id = :id")
    fun getByIdFlow(id: String): Flow<TaskList?>
    
    @Query("SELECT * FROM task_lists WHERE isDefault = 1 LIMIT 1")
    suspend fun getDefault(): TaskList?
    
    @Query("SELECT MAX(sortOrder) FROM task_lists")
    suspend fun getMaxSortOrder(): Int?
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(taskList: TaskList)
    
    @Update
    suspend fun update(taskList: TaskList)
    
    @Delete
    suspend fun delete(taskList: TaskList)
    
    @Query("SELECT COUNT(*) FROM task_lists")
    suspend fun getCount(): Int
}
