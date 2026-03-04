package forever.landc.note.ui.notes

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.repository.NoteRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import javax.inject.Inject

data class NotesUiState(
    val notebooks: List<Notebook> = emptyList(),
    val selectedNotebook: Notebook? = null,
    val documents: List<Document> = emptyList(),
    val searchQuery: String = "",
    val isSearchActive: Boolean = false,
    val isLoading: Boolean = true,
    val showCreateNotebookDialog: Boolean = false,
    val showDeleteNotebookDialog: Notebook? = null
)

@OptIn(ExperimentalCoroutinesApi::class)
@HiltViewModel
class NotesViewModel @Inject constructor(
    private val noteRepository: NoteRepository
) : ViewModel() {
    
    private val _uiState = MutableStateFlow(NotesUiState())
    val uiState: StateFlow<NotesUiState> = _uiState.asStateFlow()
    
    private val _searchQuery = MutableStateFlow("")
    
    init {
        loadData()
    }
    
    private fun loadData() {
        viewModelScope.launch {
            // 首先加载笔记本列表
            noteRepository.getAllNotebooks()
                .catch { _ -> 
                    _uiState.update { it.copy(isLoading = false) }
                }
                .collect { notebooks ->
                    val currentSelected = _uiState.value.selectedNotebook
                    // 检查当前选中的笔记本是否仍然存在
                    val selected = if (currentSelected != null && 
                        notebooks.any { it.id == currentSelected.id }) {
                        currentSelected
                    } else {
                        notebooks.firstOrNull()
                    }
                    
                    _uiState.update { 
                        it.copy(
                            notebooks = notebooks,
                            selectedNotebook = selected,
                            isLoading = false
                        )
                    }
                }
        }
        
        // 监听选中的笔记本变化，自动加载对应的文档
        viewModelScope.launch {
            _uiState
                .map { it.selectedNotebook?.id to it.searchQuery }
                .distinctUntilChanged()
                .flatMapLatest { (notebookId, query) ->
                    when {
                        query.isNotBlank() -> noteRepository.searchDocuments(query)
                        notebookId != null -> noteRepository.getDocumentsByNotebook(notebookId)
                        else -> flowOf(emptyList())
                    }
                }
                .catch { _ -> }
                .collect { documents ->
                    _uiState.update { it.copy(documents = documents) }
                }
        }
    }
    
    fun selectNotebook(notebook: Notebook) {
        _uiState.update { it.copy(selectedNotebook = notebook, searchQuery = "", isSearchActive = false) }
    }
    
    fun updateSearchQuery(query: String) {
        _uiState.update { it.copy(searchQuery = query) }
    }
    
    fun setSearchActive(active: Boolean) {
        _uiState.update { 
            it.copy(
                isSearchActive = active,
                searchQuery = if (!active) "" else it.searchQuery
            )
        }
    }
    
    fun showCreateNotebookDialog() {
        _uiState.update { it.copy(showCreateNotebookDialog = true) }
    }
    
    fun hideCreateNotebookDialog() {
        _uiState.update { it.copy(showCreateNotebookDialog = false) }
    }
    
    fun createNotebook(name: String, color: String) {
        viewModelScope.launch {
            val notebook = noteRepository.createNotebook(name, color)
            selectNotebook(notebook)
        }
    }
    
    fun showDeleteNotebookDialog(notebook: Notebook) {
        _uiState.update { it.copy(showDeleteNotebookDialog = notebook) }
    }
    
    fun hideDeleteNotebookDialog() {
        _uiState.update { it.copy(showDeleteNotebookDialog = null) }
    }
    
    fun deleteNotebook(notebook: Notebook) {
        viewModelScope.launch {
            noteRepository.deleteNotebook(notebook)
            if (_uiState.value.selectedNotebook?.id == notebook.id) {
                // 从当前列表中移除被删除的笔记本，然后选择第一个
                val remainingNotebooks = _uiState.value.notebooks.filter { it.id != notebook.id }
                val newSelected = remainingNotebooks.firstOrNull()
                _uiState.update { 
                    it.copy(
                        selectedNotebook = newSelected,
                        showDeleteNotebookDialog = null
                    )
                }
            } else {
                _uiState.update { it.copy(showDeleteNotebookDialog = null) }
            }
        }
    }
    
    fun toggleFavorite(document: Document) {
        viewModelScope.launch {
            noteRepository.toggleFavorite(document)
        }
    }
    
    fun togglePin(document: Document) {
        viewModelScope.launch {
            noteRepository.togglePin(document)
        }
    }
    
    fun deleteDocument(document: Document) {
        viewModelScope.launch {
            noteRepository.deleteDocument(document)
        }
    }
}
