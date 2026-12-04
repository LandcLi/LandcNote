import 'package:flutter/material.dart';
import 'package:landc_note/core/domain/entities/document.dart';
import 'package:landc_note/core/domain/entities/notebook.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/features/notes/presentation/pages/note_detail_page.dart';
import 'package:landc_note/features/notes/presentation/pages/notebook_detail_page.dart';

class NotesPage extends StatefulWidget {
  const NotesPage({super.key});

  @override
  State<NotesPage> createState() => _NotesPageState();
}

class _NotesPageState extends State<NotesPage> {
  List<Notebook> _notebooks = [];
  List<Document> _recent = const [];
  bool _isSearching = false;
  final _searchController = TextEditingController();
  String _searchQuery = '';

  @override
  void initState() {
    super.initState();
    _loadData();
  }

  @override
  void dispose() {
    _searchController.dispose();
    super.dispose();
  }

  Future<void> _loadData() async {
    _notebooks = locator.noteService.notebooks;
    // 排序由 core 决定，Dart 侧不自己按 updatedAt 排一遍。
    try {
      _recent = await locator.noteService.recentDocuments(limit: 5);
    } catch (_) {
      _recent = const [];
    }
    if (mounted) setState(() {});
  }

  void _toggleSearch() {
    setState(() {
      _isSearching = !_isSearching;
      if (!_isSearching) {
        _searchController.clear();
        _searchQuery = '';
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: _isSearching
            ? TextField(
                controller: _searchController,
                autofocus: true,
                decoration: const InputDecoration(
                  hintText: '搜索笔记...',
                  border: InputBorder.none,
                ),
                onChanged: (value) {
                  setState(() => _searchQuery = value);
                },
              )
            : const Text('笔记'),
        actions: [
          IconButton(
            icon: Icon(_isSearching ? Icons.close : Icons.search),
            onPressed: _toggleSearch,
          ),
          IconButton(
            icon: const Icon(Icons.create_new_folder_outlined),
            onPressed: () => _showCreateNotebookDialog(),
          ),
        ],
      ),
      body: _isSearching ? _buildSearchResults() : _buildNotebookList(),
    );
  }

  Widget _buildSearchResults() {
    if (_searchQuery.isEmpty) {
      return const Center(child: Text('输入关键词搜索笔记'));
    }

    final results = locator.noteService.searchDocuments(_searchQuery);

    if (results.isEmpty) {
      return const Center(child: Text('未找到相关笔记'));
    }

    return ListView.builder(
      itemCount: results.length,
      itemBuilder: (context, index) {
        final doc = results[index];
        final notebook = locator.noteService.getNotebook(doc.notebookId);
        return ListTile(
          leading: Icon(
            Icons.description_outlined,
            color: Theme.of(context).colorScheme.primary,
          ),
          title: Text(doc.title),
          subtitle: Text(
            '${notebook?.name ?? ''} · ${doc.getPreview(50)}',
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          onTap: () {
            Navigator.push(
              context,
              MaterialPageRoute(
                builder: (context) => NotebookDetailPage(
                  notebookId: doc.notebookId,
                  highlightDocumentId: doc.id,
                ),
              ),
            ).then((_) => _loadData());
          },
        );
      },
    );
  }

  Widget _buildNotebookList() {
    if (_notebooks.isEmpty) {
      final muted = Theme.of(context).colorScheme.onSurfaceVariant;
      return Center(
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(Icons.folder_outlined, size: 64, color: muted.withValues(alpha: 0.5)),
            const SizedBox(height: 16),
            Text('暂无笔记本', style: TextStyle(color: muted)),
            const SizedBox(height: 8),
            Text('点击右上角按钮创建新笔记本',
                style: TextStyle(color: muted, fontSize: 12)),
          ],
        ),
      );
    }

    return ListView(
      children: [
        if (_recent.isNotEmpty) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 16, 16, 4),
            child: Text(
              '最近文档',
              style: TextStyle(
                fontSize: 13,
                fontWeight: FontWeight.w600,
                color: Theme.of(context).colorScheme.primary,
              ),
            ),
          ),
          for (final doc in _recent)
            ListTile(
              dense: true,
              leading: Icon(
                doc.isFavorite ? Icons.star : Icons.history,
                size: 20,
                color: doc.isFavorite
                    ? Theme.of(context).colorScheme.tertiary
                    : null,
              ),
              title: Text(
                doc.title.isEmpty ? '未命名笔记' : doc.title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
              subtitle: Text(
                doc.getPreview(40),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
              onTap: () {
                Navigator.push(
                  context,
                  MaterialPageRoute(
                    builder: (context) => NoteDetailPage(documentId: doc.id),
                  ),
                ).then((_) => _loadData());
              },
            ),
          const Divider(height: 16),
        ],
        for (final notebook in _notebooks)
          ListTile(
            leading: Container(
              width: 40,
              height: 40,
              decoration: BoxDecoration(
                color: _parseColor(notebook.color),
                borderRadius: BorderRadius.circular(12),
              ),
              child: const Icon(Icons.folder_outlined, color: Colors.white),
            ),
            title: Text(notebook.name),
            subtitle: Text(
              '${locator.noteService.getDocumentsByNotebook(notebook.id).length} 篇笔记',
            ),
            trailing: PopupMenuButton<String>(
              onSelected: (value) => _handleNotebookAction(notebook, value),
              itemBuilder: (context) => [
                const PopupMenuItem(value: 'rename', child: Text('重命名')),
                const PopupMenuItem(value: 'delete', child: Text('删除')),
              ],
            ),
            onTap: () {
              Navigator.push(
                context,
                MaterialPageRoute(
                  builder: (context) =>
                      NotebookDetailPage(notebookId: notebook.id),
                ),
              ).then((_) => _loadData());
            },
          ),
      ],
    );
  }

  Color _parseColor(String colorHex) {
    try {
      return Color(int.parse(colorHex.replaceFirst('#', 'FF'), radix: 16));
    } catch (_) {
      return Colors.blue;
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
          content: Text('确定要删除笔记本"${notebook.name}"吗？\n该笔记本下的所有内容都将被删除。'),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: const Text('取消'),
            ),
            TextButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(
                '删除',
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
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
