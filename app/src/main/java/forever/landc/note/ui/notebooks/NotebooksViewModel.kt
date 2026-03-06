package forever.landc.note.ui.notebooks

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Notebook
import forever.landc.note.data.repository.NoteRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import javax.inject.Inject

data class NotebooksUiState(
    val notebooks: List<Notebook> = emptyList(),
    val isLoading: Boolean = true,
    val showCreateDialog: Boolean = false,
    val showRenameDialog: Boolean = false,
    val renameNotebook: Notebook? = null,
    val showDeleteDialog: Notebook? = null
)

@HiltViewModel
class NotebooksViewModel @Inject constructor(
    private val noteRepository: NoteRepository
) : ViewModel() {
    
    private val _uiState = MutableStateFlow(NotebooksUiState())
    val uiState: StateFlow<NotebooksUiState> = _uiState.asStateFlow()
    
    init {
        loadNotebooks()
    }
    
    private fun loadNotebooks() {
        viewModelScope.launch {
            noteRepository.getAllNotebooks()
                .catch { _ -> _uiState.update { it.copy(isLoading = false) } }
                .collect { notebooks ->
                    _uiState.update { 
                        it.copy(
                            notebooks = notebooks.filter { nb -> nb.parentId == null },
                            isLoading = false
                        )
                    }
                }
        }
    }
    
    fun showCreateNotebookDialog() {
        _uiState.update { it.copy(showCreateDialog = true) }
    }
    
    fun hideCreateNotebookDialog() {
        _uiState.update { it.copy(showCreateDialog = false) }
    }
    
    fun createNotebook(name: String, color: String) {
        viewModelScope.launch {
            noteRepository.createNotebook(name, color)
        }
    }
    
    fun showRenameDialog(notebook: Notebook) {
        _uiState.update { it.copy(showRenameDialog = true, renameNotebook = notebook) }
    }
    
    fun hideRenameDialog() {
        _uiState.update { it.copy(showRenameDialog = false, renameNotebook = null) }
    }
    
    fun renameNotebook(name: String) {
        viewModelScope.launch {
            _uiState.value.renameNotebook?.let { notebook ->
                noteRepository.updateNotebook(notebook.copy(name = name))
            }
        }
    }
    
    fun showDeleteNotebookDialog(notebook: Notebook) {
        _uiState.update { it.copy(showDeleteDialog = notebook) }
    }
    
    fun hideDeleteNotebookDialog() {
        _uiState.update { it.copy(showDeleteDialog = null) }
    }
    
    fun deleteNotebook(notebook: Notebook) {
        viewModelScope.launch {
            noteRepository.deleteNotebook(notebook)
        }
    }
}
