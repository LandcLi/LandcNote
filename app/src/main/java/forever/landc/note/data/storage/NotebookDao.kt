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
    
    @Query("SELECT * FROM notebooks WHERE parentId IS NULL ORDER BY sortOrder ASC, createdAt DESC")
    fun getRootNotebooks(): Flow<List<Notebook>>
    
    @Query("SELECT * FROM notebooks WHERE parentId = :parentId ORDER BY sortOrder ASC, createdAt DESC")
    fun getChildren(parentId: String): Flow<List<Notebook>>
    
    @Query("SELECT * FROM notebooks WHERE parentId = :parentId ORDER BY sortOrder ASC, createdAt DESC")
    suspend fun getChildrenList(parentId: String): List<Notebook>
    
    @Query("SELECT MAX(sortOrder) FROM notebooks WHERE parentId IS NULL")
    suspend fun getMaxSortOrder(): Int?
    
    @Query("SELECT MAX(sortOrder) FROM notebooks WHERE parentId = :parentId")
    suspend fun getMaxSortOrderByParent(parentId: String): Int?
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(notebook: Notebook)
    
    @Update
    suspend fun update(notebook: Notebook)
    
    @Delete
    suspend fun delete(notebook: Notebook)
    
    @Query("SELECT COUNT(*) FROM notebooks")
    suspend fun getCount(): Int
    
    @Query("DELETE FROM notebooks WHERE parentId = :parentId")
    suspend fun deleteByParent(parentId: String)
}
