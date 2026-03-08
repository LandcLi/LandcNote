package forever.landc.note.ui.todos

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import forever.landc.note.data.model.Priority
import forever.landc.note.data.model.Task
import forever.landc.note.data.model.TaskList
import forever.landc.note.data.model.TaskTreeItem
import forever.landc.note.data.model.TaskTreeNode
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
    val taskTree: List<TaskTreeNode> = emptyList(),
    val flatTaskList: List<TaskTreeItem> = emptyList(),
    val expandedTasks: Set<String> = emptySet(),  // 记录展开的任务ID
    val viewMode: TaskViewType = TaskViewType.ALL,
    val searchQuery: String = "",
    val isSearchActive: Boolean = false,
    val isLoading: Boolean = true,
    val showCreateListDialog: Boolean = false,
    val showDeleteListDialog: TaskList? = null,
    val showAddSubTaskDialog: String? = null,  // 父任务ID
    val showTaskDetailDialog: Task? = null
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
            when (_uiState.value.viewMode) {
                TaskViewType.TODAY -> {
                    todoRepository.getTasksDueToday()
                        .catch { }
                        .collect { tasks ->
                            _uiState.update { it.copy(tasks = tasks) }
                        }
                }
                TaskViewType.ALL -> {
                    _uiState.value.selectedList?.let { list ->
                        todoRepository.getTaskTreeByList(list.id)
                            .catch { }
                            .collect { tree ->
                                updateTaskTree(tree)
                            }
                    }
                }
                TaskViewType.SCHEDULED -> {
                    todoRepository.getScheduledTasks()
                        .catch { }
                        .collect { tasks ->
                            _uiState.update { it.copy(tasks = tasks) }
                        }
                }
                TaskViewType.COMPLETED -> {
                    todoRepository.getCompletedTasks()
                        .catch { }
                        .collect { tasks ->
                            _uiState.update { it.copy(tasks = tasks) }
                        }
                }
            }
        }
    }

    /**
     * 更新任务树并重新计算平展列表
     */
    private fun updateTaskTree(tree: List<TaskTreeNode>) {
        val expanded = _uiState.value.expandedTasks
        val flatList = flattenTree(tree, expanded)
        _uiState.update {
            it.copy(
                taskTree = tree,
                flatTaskList = flatList
            )
        }
    }

    /**
     * 根据展开状态平展树
     */
    private fun flattenTree(tree: List<TaskTreeNode>, expanded: Set<String>): List<TaskTreeItem> {
        val result = mutableListOf<TaskTreeItem>()
        tree.forEach { node ->
            result.add(TaskTreeItem(node.task, node.level, node.children.isNotEmpty()))
            if (node.task.id in expanded) {
                result.addAll(flattenTree(node.children, expanded))
            }
        }
        return result
    }

    /**
     * 切换任务的展开/折叠状态
     */
    fun toggleTaskExpand(taskId: String) {
        val currentExpanded = _uiState.value.expandedTasks
        val newExpanded = if (taskId in currentExpanded) {
            currentExpanded - taskId
        } else {
            currentExpanded + taskId
        }
        _uiState.update { state ->
            val flatList = flattenTree(state.taskTree, newExpanded)
            state.copy(expandedTasks = newExpanded, flatTaskList = flatList)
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

    /**
     * 显示添加子任务对话框
     */
    fun showAddSubTaskDialog(parentId: String) {
        _uiState.update { it.copy(showAddSubTaskDialog = parentId) }
    }

    fun hideAddSubTaskDialog() {
        _uiState.update { it.copy(showAddSubTaskDialog = null) }
    }

    /**
     * 创建子任务
     */
    fun createSubTask(parentId: String, title: String) {
        viewModelScope.launch {
            try {
                val parentTask = todoRepository.getTaskByIdSync(parentId)
                parentTask?.let {
                    todoRepository.createTask(
                        listId = it.listId,
                        title = title,
                        parentId = parentId
                    )
                    // 自动展开父任务
                    val currentExpanded = _uiState.value.expandedTasks
                    if (parentId !in currentExpanded) {
                        _uiState.update { state ->
                            val newExpanded = currentExpanded + parentId
                            val flatList = flattenTree(state.taskTree, newExpanded)
                            state.copy(expandedTasks = newExpanded, flatTaskList = flatList)
                        }
                    }
                }
            } catch (e: IllegalArgumentException) {
                // 层级超过限制
            }
            hideAddSubTaskDialog()
        }
    }

    /**
     * 检查任务是否可以添加子任务
     */
    suspend fun canAddChildTask(taskId: String): Boolean {
        return todoRepository.canAddChildTask(taskId)
    }

    fun showTaskDetail(task: Task) {
        _uiState.update { it.copy(showTaskDetailDialog = task) }
    }

    fun hideTaskDetail() {
        _uiState.update { it.copy(showTaskDetailDialog = null) }
    }
}
