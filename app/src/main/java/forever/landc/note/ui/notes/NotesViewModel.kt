package forever.landc.note.ui.notes

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Document
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.repository.NoteRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import javax.inject.Inject

data class NotesUiState(
    val notebooks: List<Notebook> = emptyList(),
    val selectedNotebook: Notebook? = null,
    val documents: List<Document> = emptyList(),
    val isLoading: Boolean = true,
    val showCreateNotebookDialog: Boolean = false,
    val showDeleteNotebookDialog: Notebook? = null
)

@HiltViewModel
class NotesViewModel @Inject constructor(
    private val noteRepository: NoteRepository
) : ViewModel() {
    
    private val _uiState = MutableStateFlow(NotesUiState())
    val uiState: StateFlow<NotesUiState> = _uiState.asStateFlow()
    
    init {
        loadNotebooks()
    }
    
    private fun loadNotebooks() {
        viewModelScope.launch {
            noteRepository.getAllNotebooks()
                .catch { e -> 
                    _uiState.update { it.copy(isLoading = false) }
                }
                .collect { notebooks ->
                    val selected = _uiState.value.selectedNotebook 
                        ?: notebooks.firstOrNull()
                    _uiState.update { 
                        it.copy(
                            notebooks = notebooks,
                            selectedNotebook = selected,
                            isLoading = false
                        )
                    }
                    selected?.let { loadDocuments(it.id) }
                }
        }
    }
    
    fun selectNotebook(notebook: Notebook) {
        _uiState.update { it.copy(selectedNotebook = notebook) }
        loadDocuments(notebook.id)
    }
    
    private fun loadDocuments(notebookId: String) {
        viewModelScope.launch {
            noteRepository.getDocumentsByNotebook(notebookId)
                .catch { e -> }
                .collect { documents ->
                    _uiState.update { it.copy(documents = documents) }
                }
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
                        notebooks = remainingNotebooks,
                        selectedNotebook = newSelected
                    )
                }
                newSelected?.let { loadDocuments(it.id) }
            }
        }
    }
    
    fun toggleFavorite(document: Document) {
        viewModelScope.launch {
            noteRepository.toggleFavorite(document)
        }
    }
    
    fun deleteDocument(document: Document) {
        viewModelScope.launch {
            noteRepository.deleteDocument(document)
        }
    }
}
