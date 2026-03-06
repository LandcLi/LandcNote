package forever.landc.note.data.repository

import forever.landc.note.data.model.ContentItem
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Folder
import forever.landc.note.data.model.FolderNode
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.model.NotebookNode
import forever.landc.note.data.storage.DocumentDao
import forever.landc.note.data.storage.FolderDao
import forever.landc.note.data.storage.NotebookDao
import kotlinx.coroutines.flow.Flow
import kotlinx.datetime.Clock
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class NoteRepository @Inject constructor(
    private val notebookDao: NotebookDao,
    private val documentDao: DocumentDao,
    private val folderDao: FolderDao
) {
    fun getAllNotebooks(): Flow<List<Notebook>> = notebookDao.getAll()

    suspend fun getAllNotebooksList(): List<Notebook> = notebookDao.getAllList()
    
    fun getNotebookById(id: String): Flow<Notebook?> = notebookDao.getByIdFlow(id)
    
    suspend fun getNotebookByIdSuspend(id: String): Notebook? = notebookDao.getById(id)
    
    fun getDocumentsByNotebook(notebookId: String): Flow<List<Document>> = 
        documentDao.getByNotebook(notebookId)
    
    fun getAllDocumentsByNotebook(notebookId: String): Flow<List<Document>> =
        documentDao.getAllByNotebook(notebookId)

    suspend fun getAllDocumentsList(): List<Document> = documentDao.getAllList()
    
    fun getFavoriteDocuments(): Flow<List<Document>> = documentDao.getFavorites()
    
    fun getDocumentById(id: String): Flow<Document?> = documentDao.getByIdFlow(id)
    
    suspend fun getDocumentByIdSuspend(id: String): Document? = documentDao.getById(id)
    
    fun searchDocuments(query: String): Flow<List<Document>> = documentDao.search(query)
    
    fun searchDocumentsInNotebook(query: String, notebookId: String): Flow<List<Document>> = 
        documentDao.searchInNotebook(query, notebookId)
    
    fun getDocumentCount(notebookId: String): Flow<Int> = documentDao.getCountByNotebook(notebookId)
    
    fun getRootNotebooks(): Flow<List<Notebook>> = notebookDao.getRootNotebooks()
    
    fun getNotebookChildren(parentId: String): Flow<List<Notebook>> = notebookDao.getChildren(parentId)
    
    suspend fun getNotebookChildrenList(parentId: String): List<Notebook> = notebookDao.getChildrenList(parentId)
    
    suspend fun buildNotebookTree(): List<NotebookNode> {
        val allNotebooks = notebookDao.getAllList()
        return buildTree(allNotebooks, null, 0)
    }
    
    private fun buildTree(
        allNotebooks: List<Notebook>,
        parentId: String?,
        depth: Int
    ): List<NotebookNode> {
        val children = allNotebooks.filter { it.parentId == parentId }
        return children.map { notebook ->
            NotebookNode(
                notebook = notebook,
                children = buildTree(allNotebooks, notebook.id, depth + 1),
                depth = depth
            )
        }
    }
    
    suspend fun createNotebook(name: String, color: String = "#2196F3", parentId: String? = null): Notebook {
        val now = Clock.System.now()
        val maxOrder = if (parentId != null) {
            notebookDao.getMaxSortOrderByParent(parentId)
        } else {
            notebookDao.getMaxSortOrder()
        }
        val notebook = Notebook(
            id = UUID.randomUUID().toString(),
            name = name,
            createdAt = now,
            updatedAt = now,
            color = color,
            sortOrder = (maxOrder ?: -1) + 1,
            parentId = parentId
        )
        notebookDao.insert(notebook)
        return notebook
    }
    
    suspend fun updateNotebook(notebook: Notebook) {
        notebookDao.update(notebook.copy(updatedAt = Clock.System.now()))
    }
    
    suspend fun toggleNotebookExpanded(notebook: Notebook) {
        notebookDao.update(notebook.copy(
            isExpanded = !notebook.isExpanded,
            updatedAt = Clock.System.now()
        ))
    }
    
    suspend fun deleteNotebook(notebook: Notebook) {
        deleteNotebookRecursive(notebook)
    }
    
    private suspend fun deleteNotebookRecursive(notebook: Notebook) {
        val children = notebookDao.getChildrenList(notebook.id)
        children.forEach { child ->
            deleteNotebookRecursive(child)
        }
        folderDao.deleteByNotebook(notebook.id)
        documentDao.deleteByNotebook(notebook.id)
        notebookDao.delete(notebook)
    }
    
    // Folder operations
    fun getFoldersByNotebook(notebookId: String): Flow<List<Folder>> = 
        folderDao.getByNotebook(notebookId)
    
    suspend fun getFoldersByNotebookList(notebookId: String): List<Folder> =
        folderDao.getByNotebookList(notebookId)
    
    suspend fun getFolderById(id: String): Folder? = folderDao.getById(id)
    
    suspend fun createFolder(name: String, notebookId: String, parentId: String? = null): Folder {
        val now = Clock.System.now()
        val maxOrder = if (parentId != null) {
            folderDao.getMaxSortOrderByParent(parentId)
        } else {
            folderDao.getMaxSortOrder(notebookId)
        }
        val folder = Folder(
            id = UUID.randomUUID().toString(),
            notebookId = notebookId,
            name = name,
            parentId = parentId,
            createdAt = now,
            updatedAt = now,
            sortOrder = (maxOrder ?: -1) + 1
        )
        folderDao.insert(folder)
        return folder
    }
    
    suspend fun updateFolder(folder: Folder) {
        folderDao.update(folder.copy(updatedAt = Clock.System.now()))
    }
    
    suspend fun toggleFolderExpanded(folder: Folder) {
        folderDao.update(folder.copy(
            isExpanded = !folder.isExpanded,
            updatedAt = Clock.System.now()
        ))
    }
    
    suspend fun deleteFolder(folder: Folder) {
        deleteFolderRecursive(folder)
    }
    
    private suspend fun deleteFolderRecursive(folder: Folder) {
        val children = folderDao.getChildrenList(folder.id)
        children.forEach { child ->
            deleteFolderRecursive(child)
        }
        documentDao.deleteByFolder(folder.id)
        folderDao.delete(folder)
    }
    
    suspend fun buildContentTree(notebookId: String): List<ContentItem> {
        val folders = folderDao.getByNotebookList(notebookId)
        val documents = documentDao.getAllList().filter { it.notebookId == notebookId }
        return buildContentList(folders, documents, null, 0)
    }
    
    private fun buildContentList(
        allFolders: List<Folder>,
        allDocuments: List<Document>,
        parentId: String?,
        depth: Int
    ): List<ContentItem> {
        val result = mutableListOf<ContentItem>()
        
        val childFolders = allFolders.filter { it.parentId == parentId }
        childFolders.forEach { folder ->
            val hasChildren = allFolders.any { it.parentId == folder.id } ||
                    allDocuments.any { it.folderId == folder.id }
            result.add(ContentItem.FolderItem(
                id = folder.id,
                name = folder.name,
                depth = depth,
                folder = folder,
                hasChildren = hasChildren,
                isExpanded = folder.isExpanded
            ))
            
            if (folder.isExpanded) {
                result.addAll(buildContentList(allFolders, allDocuments, folder.id, depth + 1))
            }
        }
        
        val folderDocs = allDocuments.filter { it.folderId == parentId }
        folderDocs.forEach { doc ->
            result.add(ContentItem.DocumentItem(
                id = doc.id,
                name = doc.title,
                depth = depth,
                document = doc
            ))
        }
        
        return result
    }
    
    suspend fun createDocument(
        notebookId: String,
        title: String,
        content: String = "",
        folderId: String? = null
    ): Document {
        val now = Clock.System.now()
        val maxOrder = if (folderId != null) {
            documentDao.getMaxSortOrderByFolder(folderId)
        } else {
            documentDao.getMaxSortOrder(notebookId)
        }
        val document = Document(
            id = UUID.randomUUID().toString(),
            notebookId = notebookId,
            title = title.ifEmpty { "无标题" },
            content = content,
            createdAt = now,
            updatedAt = now,
            sortOrder = (maxOrder ?: -1) + 1,
            folderId = folderId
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
    
    suspend fun moveDocumentToFolder(document: Document, folderId: String?) {
        val maxOrder = if (folderId != null) {
            documentDao.getMaxSortOrderByFolder(folderId)
        } else {
            documentDao.getMaxSortOrder(document.notebookId)
        }
        documentDao.update(document.copy(
            folderId = folderId,
            sortOrder = (maxOrder ?: -1) + 1,
            updatedAt = Clock.System.now()
        ))
    }
    
    suspend fun moveDocumentToNotebook(document: Document, notebookId: String) {
        val maxOrder = documentDao.getMaxSortOrder(notebookId)
        documentDao.update(document.copy(
            notebookId = notebookId,
            folderId = null,
            sortOrder = (maxOrder ?: -1) + 1,
            updatedAt = Clock.System.now()
        ))
    }
}
