package forever.landc.note.ui

import androidx.compose.runtime.Composable
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import forever.landc.note.ui.notes.NoteDetailScreen
import forever.landc.note.ui.notes.NotesScreen
import forever.landc.note.ui.search.SearchScreen
import forever.landc.note.ui.settings.SettingsScreen
import forever.landc.note.ui.todos.TaskDetailScreen
import forever.landc.note.ui.todos.TodosScreen

sealed class Screen(val route: String) {
    object Notes : Screen("notes")
    object NoteDetail : Screen("note_detail/{noteId}?notebookId={notebookId}") {
        fun createRoute(noteId: String, notebookId: String? = null) = 
            if (notebookId != null) "note_detail/$noteId?notebookId=$notebookId"
            else "note_detail/$noteId"
    }
    object Todos : Screen("todos")
    object TaskDetail : Screen("task_detail/{taskId}?listId={listId}") {
        fun createRoute(taskId: String, listId: String? = null) = 
            if (listId != null) "task_detail/$taskId?listId=$listId"
            else "task_detail/$taskId"
    }
    object Search : Screen("search")
    object Settings : Screen("settings")
}

@Composable
fun AppNavigation(
    navController: NavHostController,
    startDestination: String = Screen.Notes.route
) {
    NavHost(
        navController = navController,
        startDestination = startDestination
    ) {
        composable(Screen.Notes.route) {
            NotesScreen(
                onNoteClick = { noteId ->
                    navController.navigate(Screen.NoteDetail.createRoute(noteId))
                },
                onCreateNote = { notebookId ->
                    navController.navigate(Screen.NoteDetail.createRoute("new", notebookId))
                }
            )
        }
        
        composable(Screen.NoteDetail.route) {
            val backStackEntry = it
            val noteId = backStackEntry.arguments?.getString("noteId") ?: "new"
            val notebookId = backStackEntry.arguments?.getString("notebookId")
            NoteDetailScreen(
                noteId = noteId,
                notebookId = notebookId,
                onBack = { navController.popBackStack() }
            )
        }
        
        composable(Screen.Todos.route) {
            TodosScreen(
                onTaskClick = { taskId ->
                    navController.navigate(Screen.TaskDetail.createRoute(taskId))
                },
                onCreateTask = { listId ->
                    navController.navigate(Screen.TaskDetail.createRoute("new", listId))
                }
            )
        }
        
        composable(Screen.TaskDetail.route) { backStackEntry ->
            val taskId = backStackEntry.arguments?.getString("taskId") ?: "new"
            val listId = backStackEntry.arguments?.getString("listId")
            TaskDetailScreen(
                taskId = taskId,
                listId = listId,
                onBack = { navController.popBackStack() }
            )
        }
        
        composable(Screen.Search.route) {
            SearchScreen(
                onNoteClick = { noteId ->
                    navController.navigate(Screen.NoteDetail.createRoute(noteId))
                },
                onTaskClick = { taskId ->
                    navController.navigate(Screen.TaskDetail.createRoute(taskId))
                }
            )
        }
        
        composable(Screen.Settings.route) {
            SettingsScreen()
        }
    }
}
