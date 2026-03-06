package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.Document
import kotlinx.coroutines.flow.Flow

@Dao
interface DocumentDao {
    @Query("SELECT * FROM documents WHERE notebookId = :notebookId AND folderId IS NULL ORDER BY sortOrder ASC, updatedAt DESC")
    fun getByNotebook(notebookId: String): Flow<List<Document>>
    
    @Query("SELECT * FROM documents WHERE notebookId = :notebookId ORDER BY sortOrder ASC, updatedAt DESC")
    fun getAllByNotebook(notebookId: String): Flow<List<Document>>
    
    @Query("SELECT * FROM documents WHERE folderId = :folderId ORDER BY sortOrder ASC, updatedAt DESC")
    fun getByFolder(folderId: String): Flow<List<Document>>
    
    @Query("SELECT * FROM documents WHERE folderId = :folderId ORDER BY sortOrder ASC, updatedAt DESC")
    suspend fun getByFolderList(folderId: String): List<Document>
    
    @Query("SELECT * FROM documents WHERE id = :id")
    suspend fun getById(id: String): Document?
    
    @Query("SELECT * FROM documents WHERE id = :id")
    fun getByIdFlow(id: String): Flow<Document?>
    
    @Query("SELECT * FROM documents ORDER BY updatedAt DESC")
    fun getAll(): Flow<List<Document>>
    
    @Query("SELECT * FROM documents ORDER BY updatedAt DESC")
    suspend fun getAllList(): List<Document>
    
    @Query("SELECT * FROM documents WHERE isFavorite = 1 ORDER BY updatedAt DESC")
    fun getFavorites(): Flow<List<Document>>
    
    @Query("SELECT * FROM documents WHERE (title LIKE '%' || :query || '%' OR content LIKE '%' || :query || '%') AND notebookId = :notebookId")
    fun searchInNotebook(query: String, notebookId: String): Flow<List<Document>>
    
    @Query("SELECT * FROM documents WHERE title LIKE '%' || :query || '%' OR content LIKE '%' || :query || '%'")
    fun search(query: String): Flow<List<Document>>
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(document: Document)
    
    @Update
    suspend fun update(document: Document)
    
    @Delete
    suspend fun delete(document: Document)
    
    @Query("DELETE FROM documents WHERE notebookId = :notebookId")
    suspend fun deleteByNotebook(notebookId: String)
    
    @Query("DELETE FROM documents WHERE folderId = :folderId")
    suspend fun deleteByFolder(folderId: String)
    
    @Query("SELECT COUNT(*) FROM documents WHERE notebookId = :notebookId")
    fun getCountByNotebook(notebookId: String): Flow<Int>
    
    @Query("SELECT MAX(sortOrder) FROM documents WHERE folderId IS NULL AND notebookId = :notebookId")
    suspend fun getMaxSortOrder(notebookId: String): Int?
    
    @Query("SELECT MAX(sortOrder) FROM documents WHERE folderId = :folderId")
    suspend fun getMaxSortOrderByFolder(folderId: String): Int?
}
