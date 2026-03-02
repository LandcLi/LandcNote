package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.SubTask
import kotlinx.coroutines.flow.Flow

@Dao
interface SubTaskDao {
    @Query("SELECT * FROM subtasks WHERE taskId = :taskId ORDER BY sortOrder ASC")
    fun getByTask(taskId: String): Flow<List<SubTask>>
    
    @Query("SELECT * FROM subtasks WHERE id = :id")
    suspend fun getById(id: String): SubTask?
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(subTask: SubTask)
    
    @Update
    suspend fun update(subTask: SubTask)
    
    @Delete
    suspend fun delete(subTask: SubTask)
    
    @Query("DELETE FROM subtasks WHERE taskId = :taskId")
    suspend fun deleteByTask(taskId: String)
    
    @Query("UPDATE subtasks SET isCompleted = :completed WHERE id = :subTaskId")
    suspend fun updateCompletionStatus(subTaskId: String, completed: Boolean)
    
    @Query("SELECT COUNT(*) FROM subtasks WHERE taskId = :taskId")
    fun getCountByTask(taskId: String): Flow<Int>
    
    @Query("SELECT COUNT(*) FROM subtasks WHERE taskId = :taskId AND isCompleted = 1")
    fun getCompletedCountByTask(taskId: String): Flow<Int>
}
