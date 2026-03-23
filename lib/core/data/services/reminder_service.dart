import 'package:landc_note/core/domain/entities/task.dart';

class ReminderService {
  bool _initialized = false;

  Future<void> init() async {
    if (_initialized) return;
    _initialized = true;
  }

  Future<void> requestPermission() async {}

  Future<void> scheduleTaskReminder(Task task) async {
    if (task.reminderTime == null || task.id.isEmpty) return;
  }

  Future<void> cancelTaskReminder(String taskId) async {}

  Future<void> cancelAllReminders() async {}

  Future<List<Map<String, dynamic>>> getPendingReminders() async {
    return [];
  }
}
