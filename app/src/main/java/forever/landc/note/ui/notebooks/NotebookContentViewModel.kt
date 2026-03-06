package forever.landc.note.ui.notebooks

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.ContentItem
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Folder
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.repository.NoteRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import javax.inject.Inject

data class NotebookContentUiState(
    val notebook: Notebook? = null,
    val contentItems: List<ContentItem> = emptyList(),
    val notebooks: List<Notebook> = emptyList(),
    val isLoading: Boolean = true,
    val showQuickCreateMenu: Boolean = false,
    val isSearchMode: Boolean = false,
    val searchQuery: String = "",
    val searchResults: List<Document> = emptyList(),
    val isSearching: Boolean = false,
    val showCreateFolderDialog: Boolean = false,
    val createFolderParentId: String? = null,
    val createFolderParentDepth: Int = -1,
    val showCreateDocumentDialog: Boolean = false,
    val createDocumentFolderId: String? = null,
    val showRenameFolderDialog: Boolean = false,
    val renameFolder: Folder? = null,
    val showRenameDocumentDialog: Boolean = false,
    val renameDocument: Document? = null,
    val showDeleteFolderDialog: Folder? = null,
    val showDeleteDocumentDialog: Document? = null,
    val showMoveFolderDialog: Boolean = false,
    val moveFolder: Folder? = null,
    val showMoveDocumentDialog: Boolean = false,
    val moveDocument: Document? = null
)

@HiltViewModel
class NotebookContentViewModel @Inject constructor(
    private val noteRepository: NoteRepository
) : ViewModel() {
    
    private val _uiState = MutableStateFlow(NotebookContentUiState())
    val uiState: StateFlow<NotebookContentUiState> = _uiState.asStateFlow()
    
    private var currentNotebookId: String = ""
    
    fun loadNotebook(notebookId: String) {
        currentNotebookId = notebookId
        
        viewModelScope.launch {
            val notebook = noteRepository.getNotebookByIdSuspend(notebookId)
            val contentItems = noteRepository.buildContentTree(notebookId)
            val notebooks = noteRepository.getAllNotebooksList()
            
            _uiState.update {
                it.copy(
                    notebook = notebook,
                    contentItems = contentItems,
                    notebooks = notebooks,
                    isLoading = false
                )
            }
        }
        
        viewModelScope.launch {
            noteRepository.getFoldersByNotebook(notebookId)
                .combine(noteRepository.getAllDocumentsByNotebook(notebookId)) { folders, documents ->
                    Pair(folders, documents)
                }
                .collect { (_, _) ->
                    if (!_uiState.value.isLoading) {
                        refreshContentTree()
                    }
                }
        }
    }
    
    private suspend fun refreshContentTree() {
        val contentItems = noteRepository.buildContentTree(currentNotebookId)
        _uiState.update { it.copy(contentItems = contentItems) }
    }
    
    fun showQuickCreateMenu() {
        _uiState.update { it.copy(showQuickCreateMenu = true) }
    }
    
    fun hideQuickCreateMenu() {
        _uiState.update { it.copy(showQuickCreateMenu = false) }
    }
    
    fun showSearchMode() {
        _uiState.update { it.copy(isSearchMode = true, searchQuery = "", searchResults = emptyList()) }
    }
    
    fun hideSearchMode() {
        _uiState.update { it.copy(isSearchMode = false, searchQuery = "", searchResults = emptyList()) }
    }
    
    fun updateSearchQuery(query: String) {
        _uiState.update { it.copy(searchQuery = query) }
        
        if (query.isNotBlank()) {
            viewModelScope.launch {
                _uiState.update { it.copy(isSearching = true) }
                noteRepository.searchDocumentsInNotebook(query, currentNotebookId)
                    .first()
                    .let { results ->
                        _uiState.update { it.copy(searchResults = results, isSearching = false) }
                    }
            }
        } else {
            _uiState.update { it.copy(searchResults = emptyList(), isSearching = false) }
        }
    }
    
    fun showCreateFolderDialog(parentId: String? = null) {
        val parentDepth = if (parentId != null) {
            _uiState.value.contentItems
                .filterIsInstance<ContentItem.FolderItem>()
                .find { it.id == parentId }
                ?.depth ?: 0
        } else {
            -1
        }
        _uiState.update { it.copy(showCreateFolderDialog = true, createFolderParentId = parentId, createFolderParentDepth = parentDepth) }
    }
    
    fun hideCreateFolderDialog() {
        _uiState.update { it.copy(showCreateFolderDialog = false, createFolderParentId = null, createFolderParentDepth = -1) }
    }
    
    fun canCreateFolderAtCurrentDepth(): Boolean {
        return _uiState.value.createFolderParentDepth < 2
    }
    
    fun createFolder(name: String) {
        viewModelScope.launch {
            noteRepository.createFolder(name, currentNotebookId, _uiState.value.createFolderParentId)
        }
    }
    
    fun showCreateDocumentDialog(folderId: String? = null) {
        _uiState.update { it.copy(showCreateDocumentDialog = true, createDocumentFolderId = folderId) }
    }
    
    fun hideCreateDocumentDialog() {
        _uiState.update { it.copy(showCreateDocumentDialog = false, createDocumentFolderId = null) }
    }
    
    fun createDocument(title: String) {
        viewModelScope.launch {
            noteRepository.createDocument(currentNotebookId, title, folderId = _uiState.value.createDocumentFolderId)
        }
    }
    
    fun showRenameFolderDialog(folder: Folder) {
        _uiState.update { it.copy(showRenameFolderDialog = true, renameFolder = folder) }
    }
    
    fun hideRenameFolderDialog() {
        _uiState.update { it.copy(showRenameFolderDialog = false, renameFolder = null) }
    }
    
    fun renameFolder(name: String) {
        viewModelScope.launch {
            _uiState.value.renameFolder?.let { folder ->
                noteRepository.updateFolder(folder.copy(name = name))
            }
        }
    }
    
    fun showRenameDocumentDialog(document: Document) {
        _uiState.update { it.copy(showRenameDocumentDialog = true, renameDocument = document) }
    }
    
    fun hideRenameDocumentDialog() {
        _uiState.update { it.copy(showRenameDocumentDialog = false, renameDocument = null) }
    }
    
    fun renameDocument(title: String) {
        viewModelScope.launch {
            _uiState.value.renameDocument?.let { document ->
                noteRepository.updateDocument(document.copy(title = title))
            }
        }
    }
    
    fun showDeleteFolderDialog(folder: Folder) {
        _uiState.update { it.copy(showDeleteFolderDialog = folder) }
    }
    
    fun hideDeleteFolderDialog() {
        _uiState.update { it.copy(showDeleteFolderDialog = null) }
    }
    
    fun deleteFolder(folder: Folder) {
        viewModelScope.launch {
            noteRepository.deleteFolder(folder)
        }
    }
    
    fun showDeleteDocumentDialog(document: Document) {
        _uiState.update { it.copy(showDeleteDocumentDialog = document) }
    }
    
    fun hideDeleteDocumentDialog() {
        _uiState.update { it.copy(showDeleteDocumentDialog = null) }
    }
    
    fun deleteDocument(document: Document) {
        viewModelScope.launch {
            noteRepository.deleteDocument(document)
        }
    }
    
    fun showMoveDialog(folder: Folder) {
        _uiState.update { it.copy(showMoveFolderDialog = true, moveFolder = folder) }
    }
    
    fun hideMoveFolderDialog() {
        _uiState.update { it.copy(showMoveFolderDialog = false, moveFolder = null) }
    }
    
    fun moveFolderToNotebook(folder: Folder, notebookId: String) {
        viewModelScope.launch {
            noteRepository.updateFolder(folder.copy(notebookId = notebookId))
        }
    }
    
    fun showMoveDocumentDialog(document: Document) {
        _uiState.update { it.copy(showMoveDocumentDialog = true, moveDocument = document) }
    }
    
    fun hideMoveDocumentDialog() {
        _uiState.update { it.copy(showMoveDocumentDialog = false, moveDocument = null) }
    }
    
    fun moveDocumentToNotebook(document: Document, notebookId: String) {
        viewModelScope.launch {
            noteRepository.moveDocumentToNotebook(document, notebookId)
        }
    }
    
    fun toggleFolderExpanded(folder: Folder) {
        viewModelScope.launch {
            noteRepository.toggleFolderExpanded(folder)
        }
    }
    
    fun getFolderName(folderId: String): String? {
        return _uiState.value.contentItems
            .filterIsInstance<ContentItem.FolderItem>()
            .find { it.id == folderId }
            ?.name
    }
}
