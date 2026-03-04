package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.Document
import kotlinx.coroutines.flow.Flow

@Dao
interface DocumentDao {
    @Query("SELECT * FROM documents WHERE notebookId = :notebookId ORDER BY isPinned DESC, pinnedAt DESC, updatedAt DESC")
    fun getByNotebook(notebookId: String): Flow<List<Document>>
    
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
    
    @Query("SELECT COUNT(*) FROM documents WHERE notebookId = :notebookId")
    fun getCountByNotebook(notebookId: String): Flow<Int>
}
