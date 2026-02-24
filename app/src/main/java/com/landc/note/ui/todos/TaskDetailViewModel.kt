package com.landc.note.ui.todos

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.landc.note.data.model.Priority
import com.landc.note.data.model.Task
import com.landc.note.data.repository.TodoRepository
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
import kotlinx.datetime.atTime
import kotlinx.datetime.toInstant
import javax.inject.Inject

data class TaskDetailUiState(
    val task: Task? = null,
    val title: String = "",
    val description: String = "",
    val priority: Priority = Priority.NONE,
    val dueDate: Instant? = null,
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
    
    fun loadTask(id: String) {
        if (id == "new") {
            _uiState.update { 
                it.copy(
                    isLoading = false,
                    isNew = true
                )
            }
            return
        }
        
        viewModelScope.launch {
            val task = todoRepository.getTaskByIdSuspend(id)
            task?.let {
                _uiState.update { state ->
                    state.copy(
                        task = it,
                        title = it.title,
                        description = it.description,
                        priority = it.getPriority(),
                        dueDate = it.dueDate,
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
            val localDate = currentDate.toLocalDateTime(zone)
            localDate.date.atTime(hour, minute).toInstant(zone)
        } else {
            LocalDate.Companion.parse("2024-01-01").atTime(hour, minute).toInstant(zone)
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
                val taskList = todoRepository.getDefaultTaskList() 
                    ?: todoRepository.ensureDefaultTaskList()
                
                todoRepository.createTask(
                    listId = taskList.id,
                    title = state.title,
                    description = state.description,
                    dueDate = state.dueDate,
                    priority = state.priority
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
