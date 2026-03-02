package forever.landc.note.data.storage

import androidx.room.*
import forever.landc.note.data.model.NoteTaskLink
import kotlinx.coroutines.flow.Flow

@Dao
interface NoteTaskLinkDao {
    @Query("""
        SELECT ntl.* FROM note_task_links ntl
        WHERE ntl.documentId = :documentId
    """)
    fun getLinksByDocument(documentId: String): Flow<List<NoteTaskLink>>
    
    @Query("""
        SELECT ntl.* FROM note_task_links ntl
        WHERE ntl.taskId = :taskId
    """)
    fun getLinksByTask(taskId: String): Flow<List<NoteTaskLink>>
    
    @Query("""
        SELECT t.* FROM tasks t
        INNER JOIN note_task_links ntl ON t.id = ntl.taskId
        WHERE ntl.documentId = :documentId
    """)
    fun getTasksByDocument(documentId: String): Flow<List<forever.landc.note.data.model.Task>>
    
    @Query("""
        SELECT d.* FROM documents d
        INNER JOIN note_task_links ntl ON d.id = ntl.documentId
        WHERE ntl.taskId = :taskId
    """)
    fun getDocumentsByTask(taskId: String): Flow<List<forever.landc.note.data.model.Document>>
    
    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun insert(link: NoteTaskLink)
    
    @Delete
    suspend fun delete(link: NoteTaskLink)
    
    @Query("DELETE FROM note_task_links WHERE documentId = :documentId AND taskId = :taskId")
    suspend fun deleteLink(documentId: String, taskId: String)
    
    @Query("SELECT EXISTS(SELECT 1 FROM note_task_links WHERE documentId = :documentId AND taskId = :taskId)")
    suspend fun linkExists(documentId: String, taskId: String): Boolean
}
