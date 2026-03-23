import 'package:flutter/material.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/features/notes/presentation/pages/notes_page.dart';
import 'package:landc_note/features/notes/presentation/pages/note_detail_page.dart';
import 'package:landc_note/features/todos/presentation/pages/todos_page.dart';
import 'package:landc_note/features/todos/presentation/pages/task_detail_page.dart';
import 'package:landc_note/features/search/presentation/pages/search_page.dart';
import 'package:landc_note/features/settings/presentation/pages/settings_page.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  locator.init();
  runApp(const LandcNoteApp());
}

class LandcNoteApp extends StatelessWidget {
  const LandcNoteApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'LC记事',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        colorScheme: ColorScheme.fromSeed(seedColor: Colors.blue),
        useMaterial3: true,
      ),
      home: const MainPage(),
    );
  }
}

class MainPage extends StatefulWidget {
  const MainPage({super.key});

  @override
  State<MainPage> createState() => _MainPageState();
}

class _MainPageState extends State<MainPage> {
  int _currentIndex = 0;

  final List<Widget> _pages = const [
    NotesPage(),
    TodosPage(),
    SearchPage(),
    SettingsPage(),
  ];

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: _pages[_currentIndex],
      bottomNavigationBar: NavigationBar(
        selectedIndex: _currentIndex,
        onDestinationSelected: (index) {
          setState(() {
            _currentIndex = index;
          });
        },
        destinations: const [
          NavigationDestination(
            icon: Icon(Icons.note_outlined),
            selectedIcon: Icon(Icons.note),
            label: '笔记',
          ),
          NavigationDestination(
            icon: Icon(Icons.check_circle_outline),
            selectedIcon: Icon(Icons.check_circle),
            label: '待办',
          ),
          NavigationDestination(
            icon: Icon(Icons.search_outlined),
            selectedIcon: Icon(Icons.search),
            label: '搜索',
          ),
          NavigationDestination(
            icon: Icon(Icons.settings_outlined),
            selectedIcon: Icon(Icons.settings),
            label: '设置',
          ),
        ],
      ),
      floatingActionButton: _currentIndex == 0 || _currentIndex == 1
          ? FloatingActionButton(
              onPressed: () {
                if (_currentIndex == 0) {
                  Navigator.push(
                    context,
                    MaterialPageRoute(
                      builder: (context) => const NoteDetailPage(),
                    ),
                  ).then((_) => setState(() {}));
                } else {
                  Navigator.push(
                    context,
                    MaterialPageRoute(
                      builder: (context) => const TaskDetailPage(),
                    ),
                  ).then((_) => setState(() {}));
                }
              },
              child: Icon(_currentIndex == 0 ? Icons.note_add : Icons.task_alt),
            )
          : null,
    );
  }
}
