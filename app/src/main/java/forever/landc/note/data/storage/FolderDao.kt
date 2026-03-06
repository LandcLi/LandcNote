package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.Folder
import kotlinx.coroutines.flow.Flow

@Dao
interface FolderDao {
    @Query("SELECT * FROM folders WHERE notebookId = :notebookId ORDER BY sortOrder ASC, createdAt DESC")
    fun getByNotebook(notebookId: String): Flow<List<Folder>>
    
    @Query("SELECT * FROM folders WHERE notebookId = :notebookId ORDER BY sortOrder ASC, createdAt DESC")
    suspend fun getByNotebookList(notebookId: String): List<Folder>
    
    @Query("SELECT * FROM folders WHERE id = :id")
    suspend fun getById(id: String): Folder?
    
    @Query("SELECT * FROM folders WHERE id = :id")
    fun getByIdFlow(id: String): Flow<Folder?>
    
    @Query("SELECT * FROM folders WHERE notebookId = :notebookId AND parentId IS NULL ORDER BY sortOrder ASC, createdAt DESC")
    fun getRootFolders(notebookId: String): Flow<List<Folder>>
    
    @Query("SELECT * FROM folders WHERE parentId = :parentId ORDER BY sortOrder ASC, createdAt DESC")
    fun getChildren(parentId: String): Flow<List<Folder>>
    
    @Query("SELECT * FROM folders WHERE parentId = :parentId ORDER BY sortOrder ASC, createdAt DESC")
    suspend fun getChildrenList(parentId: String): List<Folder>
    
    @Query("SELECT MAX(sortOrder) FROM folders WHERE notebookId = :notebookId AND parentId IS NULL")
    suspend fun getMaxSortOrder(notebookId: String): Int?
    
    @Query("SELECT MAX(sortOrder) FROM folders WHERE parentId = :parentId")
    suspend fun getMaxSortOrderByParent(parentId: String): Int?
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(folder: Folder)
    
    @Update
    suspend fun update(folder: Folder)
    
    @Delete
    suspend fun delete(folder: Folder)
    
    @Query("DELETE FROM folders WHERE notebookId = :notebookId")
    suspend fun deleteByNotebook(notebookId: String)
    
    @Query("DELETE FROM folders WHERE parentId = :parentId")
    suspend fun deleteByParent(parentId: String)
}
