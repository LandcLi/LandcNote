package forever.landc.note.ui.todos

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Priority
import forever.landc.note.data.model.Task
import forever.landc.note.data.repository.TodoRepository
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.datetime.Clock
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.atTime
import kotlinx.datetime.toInstant
import kotlinx.datetime.toLocalDateTime
import javax.inject.Inject

data class TaskDetailUiState(
    val task: Task? = null,
    val title: String = "",
    val description: String = "",
    val priority: Priority = Priority.NONE,
    val dueDate: Instant? = null,
    val listId: String? = null,
    val isLoading: Boolean = true,
    val isSaved: Boolean = false,
    val isNew: Boolean = true
)

@HiltViewModel
class TaskDetailViewModel @Inject constructor(
    private val todoRepository: TodoRepository,
    savedStateHandle: SavedStateHandle
) : ViewModel() {
    
    private val taskId: String = savedStateHandle["taskId"] ?: "new"
    
    private val _uiState = MutableStateFlow(TaskDetailUiState())
    val uiState: StateFlow<TaskDetailUiState> = _uiState.asStateFlow()
    
    fun loadTask(id: String, initialListId: String? = null) {
        if (id == "new") {
            _uiState.update { 
                it.copy(
                    isLoading = false,
                    isNew = true,
                    listId = initialListId
                )
            }
            return
        }
        
        viewModelScope.launch {
            todoRepository.getTaskById(id).first()?.let { task ->
                _uiState.update { state ->
                    state.copy(
                        task = task,
                        title = task.title,
                        description = task.description,
                        priority = task.toPriorityEnum(),
                        dueDate = task.dueDate,
                        isLoading = false,
                        isNew = false
                    )
                }
            } ?: run {
                _uiState.update { it.copy(isLoading = false, isNew = true) }
            }
        }
    }
    
    fun updateTitle(title: String) {
        _uiState.update { it.copy(title = title) }
    }
    
    fun updateDescription(description: String) {
        _uiState.update { it.copy(description = description) }
    }
    
    fun updatePriority(priority: Priority) {
        _uiState.update { it.copy(priority = priority) }
    }
    
    fun updateDueDate(date: Instant) {
        _uiState.update { it.copy(dueDate = date) }
    }
    
    fun updateDueTime(hour: Int, minute: Int) {
        val currentDate = _uiState.value.dueDate
        val zone = TimeZone.currentSystemDefault()
        
        val newInstant = if (currentDate != null) {
            val localDateTime = currentDate.toLocalDateTime(zone)
            LocalDateTime(localDateTime.date, kotlinx.datetime.LocalTime(hour, minute)).toInstant(zone)
        } else {
            LocalDateTime(kotlinx.datetime.LocalDate(2024, 1, 1), kotlinx.datetime.LocalTime(hour, minute)).toInstant(zone)
        }
        
        _uiState.update { it.copy(dueDate = newInstant) }
    }
    
    fun clearDueDate() {
        _uiState.update { it.copy(dueDate = null) }
    }
    
    fun save() {
        viewModelScope.launch {
            val state = _uiState.value
            
            if (state.isNew) {
                // 使用传入的 listId，如果没有则使用默认列表
                val targetListId = state.listId ?: todoRepository.ensureDefaultTaskList().id
                
                todoRepository.createTask(
                    listId = targetListId,
                    title = state.title,
                    description = state.description,
                    dueDate = state.dueDate,
                    priority = state.priority.value
                )
            } else {
                state.task?.let { task ->
                    todoRepository.updateTask(
                        task.copy(
                            title = state.title,
                            description = state.description,
                            dueDate = state.dueDate,
                            priority = state.priority.value
                        )
                    )
                }
            }
            
            _uiState.update { it.copy(isSaved = true) }
        }
    }
    
    fun delete() {
        viewModelScope.launch {
            _uiState.value.task?.let { task ->
                todoRepository.deleteTask(task)
                _uiState.update { it.copy(isSaved = true) }
            }
        }
    }
}
