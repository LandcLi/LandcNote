package forever.landc.note.data.repository

import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.storage.DocumentDao
import forever.landc.note.data.storage.NotebookDao
import kotlinx.coroutines.flow.Flow
import kotlinx.datetime.Clock
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class NoteRepository @Inject constructor(
    private val notebookDao: NotebookDao,
    private val documentDao: DocumentDao
) {
    fun getAllNotebooks(): Flow<List<Notebook>> = notebookDao.getAll()

    suspend fun getAllNotebooksList(): List<Notebook> = notebookDao.getAllList()
    
    fun getNotebookById(id: String): Flow<Notebook?> = notebookDao.getByIdFlow(id)
    
    suspend fun getNotebookByIdSuspend(id: String): Notebook? = notebookDao.getById(id)
    
    fun getDocumentsByNotebook(notebookId: String): Flow<List<Document>> = 
        documentDao.getByNotebook(notebookId)
    
    fun getAllDocuments(): Flow<List<Document>> = documentDao.getAll()

    suspend fun getAllDocumentsList(): List<Document> = documentDao.getAllList()
    
    fun getFavoriteDocuments(): Flow<List<Document>> = documentDao.getFavorites()
    
    fun getDocumentById(id: String): Flow<Document?> = documentDao.getByIdFlow(id)
    
    suspend fun getDocumentByIdSuspend(id: String): Document? = documentDao.getById(id)
    
    fun searchDocuments(query: String): Flow<List<Document>> = documentDao.search(query)
    
    fun getDocumentCount(notebookId: String): Flow<Int> = documentDao.getCountByNotebook(notebookId)
    
    suspend fun createNotebook(name: String, color: String = "#2196F3"): Notebook {
        val now = Clock.System.now()
        val count = notebookDao.getCount()
        val notebook = Notebook(
            id = UUID.randomUUID().toString(),
            name = name,
            createdAt = now,
            updatedAt = now,
            color = color,
            sortOrder = count
        )
        notebookDao.insert(notebook)
        return notebook
    }
    
    suspend fun updateNotebook(notebook: Notebook) {
        notebookDao.update(notebook.copy(updatedAt = Clock.System.now()))
    }
    
    suspend fun deleteNotebook(notebook: Notebook) {
        documentDao.deleteByNotebook(notebook.id)
        notebookDao.delete(notebook)
    }
    
    suspend fun createDocument(
        notebookId: String,
        title: String,
        content: String = ""
    ): Document {
        val now = Clock.System.now()
        val document = Document(
            id = UUID.randomUUID().toString(),
            notebookId = notebookId,
            title = title.ifEmpty { "无标题" },
            content = content,
            createdAt = now,
            updatedAt = now
        )
        documentDao.insert(document)
        return document
    }
    
    suspend fun updateDocument(document: Document) {
        documentDao.update(document.copy(updatedAt = Clock.System.now()))
    }
    
    suspend fun deleteDocument(document: Document) {
        documentDao.delete(document)
    }
    
    suspend fun toggleFavorite(document: Document) {
        documentDao.update(document.copy(
            isFavorite = !document.isFavorite,
            updatedAt = Clock.System.now()
        ))
    }
    
    suspend fun togglePin(document: Document) {
        val now = Clock.System.now()
        documentDao.update(document.copy(
            isPinned = !document.isPinned,
            pinnedAt = if (!document.isPinned) now else null,
            updatedAt = now
        ))
    }
}
