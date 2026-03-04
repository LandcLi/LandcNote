package forever.landc.note.ui.todos

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Priority
import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList
import forever.landc.note.data.repository.TodoRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.*
import kotlinx.coroutines.launch
import javax.inject.Inject

enum class TaskViewType {
    TODAY,
    ALL,
    SCHEDULED,
    COMPLETED
}

data class TodosUiState(
    val taskLists: List<TaskList> = emptyList(),
    val selectedList: TaskList? = null,
    val tasks: List<Task> = emptyList(),
    val viewMode: TaskViewType = TaskViewType.ALL,
    val searchQuery: String = "",
    val isSearchActive: Boolean = false,
    val isLoading: Boolean = true,
    val showCreateListDialog: Boolean = false,
    val showDeleteListDialog: TaskList? = null
)

@HiltViewModel
class TodosViewModel @Inject constructor(
    private val todoRepository: TodoRepository
) : ViewModel() {
    
    private val _uiState = MutableStateFlow(TodosUiState())
    val uiState: StateFlow<TodosUiState> = _uiState.asStateFlow()
    
    init {
        loadTaskLists()
    }
    
    private fun loadTaskLists() {
        viewModelScope.launch {
            todoRepository.getAllTaskLists()
                .catch { _uiState.update { it.copy(isLoading = false) } }
                .collect { lists ->
                    if (lists.isEmpty()) {
                        val defaultList = todoRepository.ensureDefaultTaskList()
                        _uiState.update { 
                            it.copy(
                                taskLists = listOf(defaultList),
                                selectedList = defaultList,
                                isLoading = false
                            )
                        }
                    } else {
                        val selected = _uiState.value.selectedList ?: lists.first()
                        _uiState.update { 
                            it.copy(
                                taskLists = lists,
                                selectedList = selected,
                                isLoading = false
                            )
                        }
                        loadTasks()
                    }
                }
        }
    }
    
    fun selectList(list: TaskList) {
        _uiState.update { it.copy(selectedList = list, viewMode = TaskViewType.ALL, searchQuery = "", isSearchActive = false) }
        loadTasks()
    }
    
    fun setViewMode(mode: TaskViewType) {
        _uiState.update { it.copy(viewMode = mode, searchQuery = "", isSearchActive = false) }
        loadTasks()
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
        if (!active) {
            loadTasks()
        } else {
            // 搜索时加载所有任务
            viewModelScope.launch {
                todoRepository.getAllTasks()
                    .catch { }
                    .collect { tasks ->
                        _uiState.update { it.copy(tasks = tasks) }
                    }
            }
        }
    }
    
    private fun loadTasks() {
        viewModelScope.launch {
            val flow = when (_uiState.value.viewMode) {
                TaskViewType.TODAY -> todoRepository.getTasksDueToday()
                TaskViewType.ALL -> _uiState.value.selectedList?.let { 
                    todoRepository.getTasksByList(it.id) 
                } ?: flowOf(emptyList())
                TaskViewType.SCHEDULED -> todoRepository.getScheduledTasks()
                TaskViewType.COMPLETED -> todoRepository.getCompletedTasks()
            }
            
            flow.catch { }
                .collect { tasks ->
                    _uiState.update { it.copy(tasks = tasks) }
                }
        }
    }
    
    fun showCreateListDialog() {
        _uiState.update { it.copy(showCreateListDialog = true) }
    }
    
    fun hideCreateListDialog() {
        _uiState.update { it.copy(showCreateListDialog = false) }
    }
    
    fun createList(name: String, color: String) {
        viewModelScope.launch {
            val list = todoRepository.createTaskList(name, color)
            selectList(list)
        }
    }
    
    fun showDeleteListDialog(list: TaskList) {
        _uiState.update { it.copy(showDeleteListDialog = list) }
    }
    
    fun hideDeleteListDialog() {
        _uiState.update { it.copy(showDeleteListDialog = null) }
    }
    
    fun deleteList(list: TaskList) {
        viewModelScope.launch {
            todoRepository.deleteTaskList(list)
            if (_uiState.value.selectedList?.id == list.id) {
                _uiState.update { 
                    it.copy(selectedList = _uiState.value.taskLists.firstOrNull())
                }
            }
        }
    }
    
    fun toggleTaskCompletion(task: Task) {
        viewModelScope.launch {
            todoRepository.toggleTaskCompletion(task)
        }
    }
    
    fun deleteTask(task: Task) {
        viewModelScope.launch {
            todoRepository.deleteTask(task)
        }
    }
}
