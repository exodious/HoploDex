//! The one integration-test program (#77 step 9): every `tests/*_test.rs` file is a
//! module of it, so the crate links once instead of once per file. A new test file
//! needs a `mod` line here (`test_files_test` fails without one: `autotests` is off).
//!
//! `performance_test` and `import_largest_test` (release-only, `#[ignore]`d, run by
//! name), `import_reader_test` (a release also builds it on the `e2e` profile, alone:
//! docs/development/testing.md), `macos_screen_lock_test` (its own `main`), `portability_test` and
//! `tiff_preview_test` (they change environment variables, which is sound only while
//! no other test's thread reads the environment, so under `cargo test` they mustn't
//! share a process with the rest), and `release_upgrade_test` (it keys with the
//! pinned KDF, which a `test-kdf` build can choose only for a whole process) and
//! `log_contents_test` (it installs the process-wide logger) stay programs of their
//! own.

mod linked_copies_support;
#[path = "support/preview_support.rs"]
mod preview_support;
mod rebuild_edge_test;
mod sheets;
mod support;

mod accessory_spreadsheet_test;
mod accessory_test;
mod acl_manifest_test;
mod acquisition_test;
mod action_type_test;
mod amount_cap_test;
mod app_version_test;
mod attachment_size_test;
mod backup_due_tracking_test;
mod backup_location_change_test;
mod backup_test;
mod budget_test;
mod bulk_edit_test;
mod caliber_guess_test;
mod cartridge_catalog_test;
mod cartridge_test;
mod chooser_details_test;
mod chosen_paths_test;
mod collection_sort_test;
mod core_dumps_test;
mod core_features_test;
mod csp_test;
mod database_open_test;
mod deletion_wipe_test;
mod disk_full_test;
mod disposition_reversal_test;
mod document_test;
mod document_types_test;
mod entry_suggestions_test;
mod entry_text_test;
mod exit_wait_test;
mod export_database_test;
mod export_test;
mod feature_guards_test;
mod file_swap_test;
mod firearm_lifecycle_test;
mod fts_search_test;
mod hand_off_test;
mod human_seed_coverage_test;
mod identification_test;
mod identity_uniqueness_test;
mod import_batch_test;
mod import_binding_test;
mod import_dates_sheets_test;
mod import_db_apply_test;
mod import_db_budget_test;
mod import_db_list_test;
mod import_db_locations_test;
mod import_db_lock_test;
mod import_db_policy_test;
mod import_db_sources_test;
mod import_export_test;
mod import_matching_test;
mod import_template_test;
mod incremental_reclaim_test;
mod insurance_policy_test;
mod insurance_status_test;
mod keyring_test;
mod last_saved_version_test;
mod linked_copies_apply_lock_test;
mod linked_copies_apply_test;
mod linked_copies_budget_test;
mod linked_copies_compare_copy_lock_test;
mod linked_copies_compare_lock_test;
mod linked_copies_deferred_test;
mod linked_copies_desktop_test;
mod linked_copies_digest_test;
mod linked_copies_faults_test;
mod linked_copies_folder_test;
mod linked_copies_hung_test;
mod linked_copies_late_test;
mod linked_copies_move_test;
mod linked_copies_over_limit_test;
mod linked_copies_relist_test;
mod linked_copies_restored_test;
mod linked_copies_screens_test;
mod linked_copies_test;
mod linked_copies_words_test;
mod linux_session_end_test;
mod linux_session_lock_test;
mod list_accessories_test;
mod list_firearms_test;
mod lock_held_test;
// An unused import in each of these two approved files is left as approved.
#[allow(unused_imports)]
mod lock_per_computer_test;
mod lock_test;
mod lock_while_commands_wait_test;
mod log_lines_test;
mod machine_settings_test;
mod mount_lifecycle_test;
mod mount_test;
mod mounted_list_test;
mod new_copy_lock_test;
mod nickname_test;
mod open_document_test;
mod original_marks_warning_test;
mod os_keyring_test;
mod page_paths_test;
mod passphrase_change_test;
mod passphrase_dialog_test;
mod passphrase_period_reason_test;
mod passphrase_period_test;
mod passphrase_protection_test;
mod pdf_preview_test;
mod pending_changes_test;
mod pending_resume_test;
mod photo_add_queue_test;
mod photo_drop_lock_test;
mod photo_rewrite_test;
mod photo_storage_test;
mod photo_test;
mod photo_view_queue_test;
mod physical_details_test;
mod policy_deletion_test;
mod policy_search_test;
mod policy_spreadsheet_test;
mod portal_keyring_test;
mod portal_opener_test;
mod preview_text_test;
mod project_pages_test;
mod query_plan_test;
mod record_identifier_test;
mod record_numbers_test;
mod registration_test;
mod released_migrations_test;
mod remaining_waits_lock_test;
mod restore_apply_test;
mod restore_budget_test;
mod restore_compare_test;
mod restore_deleted_test;
mod restore_insurance_test;
mod restore_locations_test;
mod restore_lock_test;
mod restore_sources_test;
mod restore_test;
mod review_dates_test;
mod rollback_cache_test;
mod sandbox_reach_test;
mod scratch_ownership_test;
mod seed_sandbox_test;
mod serial_attestation_test;
mod session_scope_test;
mod session_test;
mod stopped_step_lock_test;
mod storage_coverage_test;
mod storage_location_test;
mod suppressor_test;
mod take_over_test;
mod test_files_test;
mod test_kdf_startup_test;
mod text_limits_test;
mod tiff_helper_test;
mod troubleshooting_log_test;
#[allow(unused_imports)]
mod upgrade_lock_test;
mod upgrade_steps_test;
mod upgrade_test;
mod valuation_test;
mod webkit_sandbox_test;
