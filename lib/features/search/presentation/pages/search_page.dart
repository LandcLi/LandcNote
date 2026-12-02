import 'package:flutter/material.dart';
import 'package:landc_note/core/data/services/search_service.dart';
import 'package:landc_note/core/di/injection.dart';
import 'package:landc_note/features/notes/presentation/pages/note_detail_page.dart';
import 'package:landc_note/features/todos/presentation/pages/task_detail_page.dart';

class SearchPage extends StatefulWidget {
  const SearchPage({super.key});

  @override
  State<SearchPage> createState() => _SearchPageState();
}

class _SearchPageState extends State<SearchPage> {
  final _searchController = TextEditingController();
  List<SearchResult> _results = [];
  bool _isSearching = false;
  String _filterType = 'all';

  @override
  void initState() {
    super.initState();
  }

  @override
  void dispose() {
    _searchController.dispose();
    super.dispose();
  }

  void _search(String query) {
    if (query.isEmpty) {
      setState(() => _results = []);
      return;
    }

    setState(() => _isSearching = true);

    final results = _filterType == 'all'
        ? locator.searchService.search(query)
        : locator.searchService.searchByType(query, _filterType);

    setState(() {
      _results = results;
      _isSearching = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: TextField(
          controller: _searchController,
          decoration: const InputDecoration(
            hintText: '搜索笔记和任务...',
            border: InputBorder.none,
          ),
          onChanged: _search,
          autofocus: true,
        ),
        actions: [
          if (_searchController.text.isNotEmpty)
            IconButton(
              icon: const Icon(Icons.clear),
              onPressed: () {
                _searchController.clear();
                setState(() => _results = []);
              },
            ),
          PopupMenuButton<String>(
            initialValue: _filterType,
            onSelected: (value) {
              setState(() => _filterType = value);
              _search(_searchController.text);
            },
            itemBuilder: (context) => [
              const PopupMenuItem(value: 'all', child: Text('全部')),
              const PopupMenuItem(value: 'note', child: Text('笔记')),
              const PopupMenuItem(value: 'task', child: Text('任务')),
            ],
          ),
        ],
      ),
      body: _buildBody(),
    );
  }

  Widget _buildBody() {
    if (_isSearching) {
      return const Center(child: CircularProgressIndicator());
    }

    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    if (_searchController.text.isEmpty) {
      return Center(
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(Icons.search, size: 64, color: muted.withValues(alpha: 0.5)),
            const SizedBox(height: 16),
            Text('输入关键词搜索', style: TextStyle(color: muted)),
          ],
        ),
      );
    }

    if (_results.isEmpty) {
      return Center(
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(Icons.search_off, size: 64, color: muted.withValues(alpha: 0.5)),
            const SizedBox(height: 16),
            Text('未找到"${_searchController.text}"相关结果', style: TextStyle(color: muted)),
          ],
        ),
      );
    }

    return ListView.builder(
      itemCount: _results.length,
      itemBuilder: (context, index) {
        final result = _results[index];
        return ListTile(
          leading: Icon(
            result.type == 'note' ? Icons.description : Icons.task,
            color: result.type == 'note'
                ? Theme.of(context).colorScheme.primary
                : Theme.of(context).colorScheme.tertiary,
          ),
          title: Text(result.title),
          subtitle: result.preview != null
              ? Text(
                  result.preview!,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                )
              : null,
          trailing: Text(
            _formatDate(result.updatedAt),
            style: Theme.of(context).textTheme.bodySmall,
          ),
          onTap: () => _openResult(result),
        );
      },
    );
  }

  String _formatDate(DateTime date) {
    final now = DateTime.now();
    final diff = now.difference(date);

    if (diff.inDays == 0) {
      return '今天';
    } else if (diff.inDays < 7) {
      return '${diff.inDays}天前';
    } else {
      return '${date.month}/${date.day}';
    }
  }

  void _openResult(SearchResult result) {
    if (result.type == 'note') {
      Navigator.push(
        context,
        MaterialPageRoute(
          builder: (context) => NoteDetailPage(documentId: result.id),
        ),
      );
    } else {
      Navigator.push(
        context,
        MaterialPageRoute(
          builder: (context) => TaskDetailPage(taskId: result.id),
        ),
      );
    }
  }
}
