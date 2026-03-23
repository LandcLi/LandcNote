import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/notebook.dart';
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/features/notes/presentation/pages/note_detail_page.dart';

class NotesPage extends StatefulWidget {
  const NotesPage({super.key});

  @override
  State<NotesPage> createState() => _NotesPageState();
}

class _NotesPageState extends State<NotesPage> {
  Notebook? _selectedNotebook;
  List<Notebook> _notebooks = [];
  List<Document> _documents = [];

  @override
  void initState() {
    super.initState();
    _loadData();
  }

  void _loadData() {
    locator.init();
    _notebooks = locator.noteService.notebooks;
    if (_notebooks.isNotEmpty) {
      _selectedNotebook = _notebooks.first;
      _documents =
          locator.noteService.getDocumentsByNotebook(_selectedNotebook!.id);
    }
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('笔记'),
        actions: [
          IconButton(
            icon: const Icon(Icons.create_new_folder_outlined),
            onPressed: () => _showCreateNotebookDialog(),
          ),
        ],
      ),
      drawer: _notebooks.isEmpty
          ? null
          : Drawer(
              child: ListView(
                children: [
                  const DrawerHeader(
                    decoration: BoxDecoration(color: Colors.blue),
                    child: Text(
                      '笔记本',
                      style: TextStyle(color: Colors.white, fontSize: 24),
                    ),
                  ),
                  ..._notebooks.map((notebook) => ListTile(
                        leading: Container(
                          width: 24,
                          height: 24,
                          decoration: BoxDecoration(
                            color: _parseColor(notebook.color),
                            borderRadius: BorderRadius.circular(4),
                          ),
                        ),
                        title: Text(notebook.name),
                        selected: _selectedNotebook?.id == notebook.id,
                        onTap: () {
                          setState(() {
                            _selectedNotebook = notebook;
                            _documents = locator.noteService
                                .getDocumentsByNotebook(notebook.id);
                          });
                          Navigator.pop(context);
                        },
                        trailing: PopupMenuButton<String>(
                          onSelected: (value) =>
                              _handleNotebookAction(notebook, value),
                          itemBuilder: (context) => [
                            const PopupMenuItem(
                                value: 'rename', child: Text('重命名')),
                            const PopupMenuItem(
                                value: 'delete', child: Text('删除')),
                          ],
                        ),
                      )),
                ],
              ),
            ),
      body: _selectedNotebook == null
          ? const Center(child: Text('请选择或创建笔记本'))
          : _buildDocumentList(),
    );
  }

  Widget _buildDocumentList() {
    if (_documents.isEmpty) {
      return const Center(
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(Icons.note_add_outlined, size: 64, color: Colors.grey),
            SizedBox(height: 16),
            Text('暂无文档', style: TextStyle(color: Colors.grey)),
            SizedBox(height: 8),
            Text('点击右下角按钮创建新文档',
                style: TextStyle(color: Colors.grey, fontSize: 12)),
          ],
        ),
      );
    }

    return ListView.builder(
      itemCount: _documents.length,
      itemBuilder: (context, index) {
        final doc = _documents[index];
        return ListTile(
          leading: Icon(
            doc.isFavorite ? Icons.star : Icons.description_outlined,
            color: doc.isFavorite ? Colors.amber : null,
          ),
          title: Text(doc.title),
          subtitle: Text(
            doc.getPreview(50),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          trailing: Text(
            _formatDate(doc.updatedAt),
            style: Theme.of(context).textTheme.bodySmall,
          ),
          onTap: () async {
            await Navigator.push(
              context,
              MaterialPageRoute(
                builder: (context) => NoteDetailPage(documentId: doc.id),
              ),
            );
            _loadData();
          },
        );
      },
    );
  }

  Color _parseColor(String colorHex) {
    try {
      return Color(int.parse(colorHex.replaceFirst('#', 'FF'), radix: 16));
    } catch (_) {
      return Colors.blue;
    }
  }

  String _formatDate(DateTime date) {
    final now = DateTime.now();
    final diff = now.difference(date);

    if (diff.inDays == 0) {
      return '${date.hour.toString().padLeft(2, '0')}:${date.minute.toString().padLeft(2, '0')}';
    } else if (diff.inDays < 7) {
      return '${diff.inDays}天前';
    } else {
      return '${date.month}/${date.day}';
    }
  }

  void _showCreateNotebookDialog() {
    final controller = TextEditingController();
    showDialog(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('新建笔记本'),
        content: TextField(
          controller: controller,
          decoration: const InputDecoration(
            labelText: '笔记本名称',
            hintText: '请输入笔记本名称',
          ),
          autofocus: true,
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('取消'),
          ),
          TextButton(
            onPressed: () async {
              if (controller.text.isNotEmpty) {
                await locator.noteService.createNotebook(controller.text);
                Navigator.pop(context);
                _loadData();
              }
            },
            child: const Text('创建'),
          ),
        ],
      ),
    );
  }

  void _handleNotebookAction(Notebook notebook, String action) async {
    if (action == 'delete') {
      final confirmed = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: const Text('确认删除'),
          content: Text('确定要删除笔记本"${notebook.name}"吗？\n该笔记本下的所有文档都将被删除。'),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: const Text('取消'),
            ),
            TextButton(
              onPressed: () => Navigator.pop(context, true),
              child: const Text('删除', style: TextStyle(color: Colors.red)),
            ),
          ],
        ),
      );

      if (confirmed == true) {
        await locator.noteService.deleteNotebook(notebook.id);
        _loadData();
      }
    } else if (action == 'rename') {
      final controller = TextEditingController(text: notebook.name);
      final newName = await showDialog<String>(
        context: context,
        builder: (context) => AlertDialog(
          title: const Text('重命名笔记本'),
          content: TextField(
            controller: controller,
            decoration: const InputDecoration(labelText: '笔记本名称'),
            autofocus: true,
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context),
              child: const Text('取消'),
            ),
            TextButton(
              onPressed: () => Navigator.pop(context, controller.text),
              child: const Text('确定'),
            ),
          ],
        ),
      );

      if (newName != null && newName.isNotEmpty) {
        await locator.noteService
            .updateNotebook(notebook.copyWith(name: newName));
        _loadData();
      }
    }
  }
}
