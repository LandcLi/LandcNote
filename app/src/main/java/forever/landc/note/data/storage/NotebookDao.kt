package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.Notebook
import kotlinx.coroutines.flow.Flow

@Dao
interface NotebookDao {
    @Query("SELECT * FROM notebooks ORDER BY sortOrder ASC, createdAt DESC")
    fun getAll(): Flow<List<Notebook>>
    
    @Query("SELECT * FROM notebooks ORDER BY sortOrder ASC, createdAt DESC")
    suspend fun getAllList(): List<Notebook>
    
    @Query("SELECT * FROM notebooks WHERE id = :id")
    suspend fun getById(id: String): Notebook?
    
    @Query("SELECT * FROM notebooks WHERE id = :id")
    fun getByIdFlow(id: String): Flow<Notebook?>
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(notebook: Notebook)
    
    @Update
    suspend fun update(notebook: Notebook)
    
    @Delete
    suspend fun delete(notebook: Notebook)
    
    @Query("SELECT COUNT(*) FROM notebooks")
    suspend fun getCount(): Int
}
