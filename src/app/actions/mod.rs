//! Carrying out the queued `Action`s, routed by domain.

mod integrations;
mod items;
mod library_import;
mod viewer_clips;

use super::*;

impl App {
    pub(super) fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            a @ (Action::Click(..) | Action::SelectAll | Action::ClearSelection | Action::TrashSelected | Action::RestoreSelected | Action::ConfirmDeleteForever | Action::ConfirmEmptyTrash | Action::AddToFolder(..) | Action::RemoveFromFolder(..) | Action::AddTag(..) | Action::RemoveTag(..) | Action::SetRating(..) | Action::ToastButton(..) | Action::UndoAi { .. } | Action::UndoStep(..) | Action::CopyPaths(..) | Action::StartRename(..) | Action::RenameItem(..) | Action::CopyFiles | Action::Paste | Action::LinkItems(..) | Action::UnlinkItems(..) | Action::GoToItem(..) | Action::NewTagGroup(..) | Action::RenameTagGroup(..) | Action::DeleteTagGroup(..) | Action::ToggleTagGroup(..) | Action::SetTagGroup(..) | Action::Undo | Action::Redo | Action::ClearAiHint | Action::ToggleSection(..) | Action::FocusTagInput | Action::CopyMeta(..) | Action::PasteMeta(..) | Action::NavBack | Action::NavForward | Action::SetField(..) | Action::FieldSmartFolder(..) | Action::NewField | Action::RenameField(..) | Action::ConfirmDeleteField(..) | Action::SetFolderColor(..) | Action::ToggleFolder(..) | Action::MoveFolder(..) | Action::BatchRename(..) | Action::SetView(..) | Action::ToggleTagFilter(..) | Action::SetColorFilter(..) | Action::NewFolder(..) | Action::RenameFolder(..) | Action::ConfirmDeleteFolder(..) | Action::RenameTag(..) | Action::ConfirmDeleteTag(..)) => self.apply_items(ctx, a),
            a @ (Action::OpenViewer(..) | Action::OpenViewerAt(..) | Action::CloseViewer | Action::ViewerStep(..) | Action::PdfPage(..) | Action::PdfWheel(..) | Action::Media(..) | Action::Activate(..) | Action::VolumeChanged | Action::CaptureFrame(..) | Action::FrameAsThumbnail(..) | Action::Compare(..) | Action::FindCandidates(..) | Action::ProcessStreams(..) | Action::AddClip(..) | Action::DeleteClips(..) | Action::DeleteCandidates(..) | Action::KeepClip(..) | Action::SetClipRange(..) | Action::RenameClip(..) | Action::ExportClip(..) | Action::SliceRange { .. } | Action::CopySlicedPath(..) | Action::ExportClips(..) | Action::ExportMergedClips(..) | Action::PickChat(..) | Action::PickSubtitle(..) | Action::ExportAssSubtitles(..) | Action::ExportChatAss(..) | Action::PinReference(..) | Action::ToggleSlideshow) => self.apply_viewer_clips(ctx, a),
            a @ (Action::ExportSelected | Action::ImportFiles | Action::ImportFolder | Action::ImportPaths(..) | Action::ImportByMode(..) | Action::StartImportWith { .. } | Action::StartImport { .. } | Action::RefreshMissing | Action::RelinkItem(..) | Action::RelinkInFolder | Action::WatchFoldersDialog | Action::ScanWatchFolders | Action::SaveSmartFolder | Action::NewSmartIn { .. } | Action::RenameSmartFolder(..) | Action::ToggleSmart(..) | Action::MoveSmart(..) | Action::UpdateSmartFilter(..) | Action::EditSmartFilter(..) | Action::RestoreDefaultSmart | Action::PreviewAutoRules { .. } | Action::ApplyAutoRules { .. } | Action::BackupsDialog | Action::FindSimilar(..) | Action::FindDuplicates | Action::FindExactDuplicates | Action::CheckIntegrity | Action::ResolveDuplicates { .. } | Action::RerunResults | Action::RegenerateThumbnails(..) | Action::DeleteSmartFolder(..) | Action::OpenConvertImages(..) | Action::ExportInventory { .. } | Action::OpenLibraryDialog | Action::CreateLibraryDialog | Action::OpenLibrary(..)) => self.apply_library_import(ctx, a),
            a @ (Action::GrantMcp { .. } | Action::OpenPath(..) | Action::RevealPath(..) | Action::OpenExternal(..) | Action::ShellMenu(..) | Action::ShowInExplorer(..) | Action::OpenSettings | Action::ShowShortcuts | Action::SetThemePreset(..) | Action::SetCustomTheme(..) | Action::ToggleDarkLight | Action::SetUiDensity(..) | Action::SetViewMode(..) | Action::ToggleCardOverlays | Action::ShowUpdatePrompt | Action::OpenSettingsAt(..) | Action::InstallFfmpeg | Action::OpenWith(..) | Action::ExportPremiereXml | Action::ExportPremiereXmlFor(..) | Action::SendToNle { .. } | Action::InstallPremiereCep | Action::AutoInstallPremiereCep | Action::OpenNleBridgeFolder | Action::OpenYtdlp | Action::OpenWhisper(..) | Action::CancelJob(..) | Action::ShowJob(..) | Action::RunExtension { .. } | Action::AddExtension(..) | Action::TrustExtensionAsk(..) | Action::RemoveExtension(..) | Action::CheckExtension(..) | Action::OpenExtensionUi(..) | Action::ReloadExtensions) => self.apply_integrations(ctx, a),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_section_and_set_rating_actions_update_state() {
        let root = std::env::temp_dir().join(format!("orangelink-actions-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(serde_json::json!({
            "id": "i1", "name": "clip", "file_name": "clip.mp4", "ext": "mp4",
            "kind": "video", "size": 100, "width": 1280, "height": 720, "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        lib.insert_item(it);
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        app.lib = Some(lib);

        app.act(Action::ToggleSection("tags".into()));
        app.act(Action::SetRating(vec!["i1".into()], 4));
        app.process_actions(&ctx);
        assert!(app.config.collapsed_sections.iter().any(|s| s == "tags"));
        assert_eq!(app.lib.as_ref().unwrap().items["i1"].rating, 4);

        app.act(Action::ToggleSection("tags".into()));
        app.process_actions(&ctx);
        assert!(!app.config.collapsed_sections.iter().any(|s| s == "tags"));
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn test_app_with_video(name: &str) -> (App, std::path::PathBuf, egui::Context) {
        let root = std::env::temp_dir().join(format!("orangelink-actions-{name}-{}", crate::model::new_id()));
        let mut lib = Library::create(&root).unwrap();
        let it: Item = serde_json::from_value(serde_json::json!({
            "id": "v1", "name": "demo", "file_name": "demo.mp4", "ext": "mp4",
            "kind": "video", "size": 200, "width": 1920, "height": 1080, "duration": 60.0,
            "added_at": 0, "modified_at": 0
        }))
        .unwrap();
        lib.insert_item(it);
        let ctx = egui::Context::default();
        let mut app = App::with_config(&ctx, Config::default());
        app.lib = Some(lib);
        app.visible = vec!["v1".into()];
        (app, root, ctx)
    }

    #[test]
    fn tag_rename_and_trash_restore_actions_round_trip() {
        let (mut app, root, ctx) = test_app_with_video("tags");
        app.act(Action::AddTag(vec!["v1".into()], "  hero  ".into()));
        app.act(Action::RenameItem("v1".into(), "  renamed  ".into()));
        app.process_actions(&ctx);
        let it = &app.lib.as_ref().unwrap().items["v1"];
        assert_eq!(it.tags, vec!["hero".to_string()]);
        assert_eq!(it.name, "renamed");

        app.selected.insert("v1".into());
        app.act(Action::TrashSelected);
        app.process_actions(&ctx);
        assert!(app.lib.as_ref().unwrap().items["v1"].deleted);
        assert!(app.selected.is_empty());

        app.selected.insert("v1".into());
        app.act(Action::RestoreSelected);
        app.process_actions(&ctx);
        assert!(!app.lib.as_ref().unwrap().items["v1"].deleted);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn clip_actions_add_rename_range_and_delete_on_video_item() {
        let (mut app, root, ctx) = test_app_with_video("clips");
        app.act(Action::AddClip("v1".into(), 5.0, 15.0, Some("intro".into())));
        app.process_actions(&ctx);
        let cid = app.lib.as_ref().unwrap().items["v1"].clips[0].id.clone();

        app.act(Action::RenameClip("v1".into(), cid.clone(), "opening".into()));
        app.act(Action::SetClipRange("v1".into(), cid.clone(), 2.0, 20.0));
        app.process_actions(&ctx);
        let c = &app.lib.as_ref().unwrap().items["v1"].clips[0];
        assert_eq!(c.name, "opening");
        assert_eq!((c.start, c.end), (2.0, 20.0));

        app.act(Action::DeleteClips("v1".into(), vec![cid]));
        app.process_actions(&ctx);
        assert!(app.lib.as_ref().unwrap().items["v1"].clips.is_empty());
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn selection_and_filter_actions_update_view_and_selection() {
        let (mut app, root, ctx) = test_app_with_video("sel");
        app.act(Action::SelectAll);
        app.act(Action::ToggleTagFilter("alpha".into()));
        app.act(Action::SetColorFilter(Some([10, 20, 30])));
        app.process_actions(&ctx);
        assert!(app.selected.contains("v1"));
        assert_eq!(app.tag_filter, vec!["alpha".to_string()]);
        assert_eq!(app.color_filter, Some([10, 20, 30]));

        app.act(Action::ClearSelection);
        app.act(Action::ToggleTagFilter("alpha".into()));
        app.act(Action::SetColorFilter(None));
        app.process_actions(&ctx);
        assert!(app.selected.is_empty());
        assert!(app.tag_filter.is_empty());
        assert_eq!(app.color_filter, None);
        drop(app);
        let _ = std::fs::remove_dir_all(&root);
    }
}
