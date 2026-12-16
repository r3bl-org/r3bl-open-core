// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::types::{git_command_args::{GIT_ARG_GIT_DIR, GIT_ARG_PORCELAIN},
                   git_command_names::{GIT_CMD_REV_PARSE, GIT_CMD_STATUS, GIT_PROGRAM}};
use crate::{CommandRunOutcome, RepoStatus, Run};

/// Runs `git status --porcelain` and reports whether the git working tree is clean or
/// dirty. It is dirty if files exist that aren't committed yet (staged, unstaged, or
/// untracked).
pub async fn try_is_working_tree_clean() -> CommandRunOutcome<RepoStatus> {
    let mut cmd = command!(
        program => GIT_PROGRAM,
        args => GIT_CMD_STATUS, GIT_ARG_PORCELAIN
    );

    let res_output = cmd.run().await;
    let Ok(output) = res_output else {
        #[allow(
            clippy::unwrap_used,
            reason = "Error is already checked via let Ok() else"
        )]
        let err = res_output.unwrap_err();
        return CommandRunOutcome {
            result: Err(err),
            command: cmd,
        };
    };

    let status = if output.is_empty() {
        RepoStatus::Clean
    } else {
        RepoStatus::Dirty
    };

    CommandRunOutcome {
        result: Ok(status),
        command: cmd,
    }
}

/// Checks if we're in a git repository.
#[allow(clippy::map_unwrap_or)]
pub async fn try_is_git_repo() -> CommandRunOutcome<bool> {
    let mut command = command!(
        program => GIT_PROGRAM,
        args => GIT_CMD_REV_PARSE, GIT_ARG_GIT_DIR
    );

    let res_output = command.run().await;
    let is_repo = res_output.map(|_output| true).unwrap_or(false);

    CommandRunOutcome {
        result: Ok(is_repo),
        command,
    }
}

#[cfg(test)]
mod tests {
    use super::{super::{git_test_fixtures::helper_setup_git_repo_with_commit,
                        types::{git_command_names::{GIT_CMD_ADD, GIT_CMD_COMMIT,
                                                    GIT_CMD_CONFIG, GIT_CMD_INIT},
                                git_config_keys::{GIT_CONFIG_COMMIT_GPGSIGN,
                                                  GIT_CONFIG_USER_EMAIL,
                                                  GIT_CONFIG_USER_NAME},
                                test_config::{TEST_EMAIL, TEST_GPG_SIGN_DISABLED,
                                              TEST_INITIAL_COMMIT_MSG, TEST_USER_NAME}}},
                *};
    use crate::{TempDir, try_cd, try_write_file};

    async fn test_try_is_working_tree_clean() -> miette::Result<()> {
        with_saved_pwd!(async {
            let temp_dir_root = TempDir::try_new()?;
            let git_folder = temp_dir_root.try_create_subdir("test_git_folder")?;
            try_cd(&git_folder)?;

            // Assert that running command will error out before git init.
            assert!(try_is_working_tree_clean().await.result.is_err());

            // Run git init.
            let _unused: Vec<_> = command!(program => GIT_PROGRAM, args => GIT_CMD_INIT)
                .run()
                .await?;

            // Assert that the working tree is clean after git init.
            assert_eq!(
                try_is_working_tree_clean().await.result?,
                RepoStatus::Clean
            );

            // Create a file.
            try_write_file(git_folder, "test_file.txt", "test content")?;

            // Assert that the working tree is dirty after creating a file.
            assert_eq!(
                try_is_working_tree_clean().await.result?,
                RepoStatus::Dirty
            );

            // Stage the file.
            let _unused: Vec<_> =
                command!(program => GIT_PROGRAM, args => GIT_CMD_ADD, "test_file.txt")
                    .run()
                    .await?;

            // Working tree is still dirty (changes are staged but not committed).
            assert_eq!(
                try_is_working_tree_clean().await.result?,
                RepoStatus::Dirty
            );

            // Configure git user for commit. This is necessary to create a commit. This
            // test assumes an environment where no prior local or global git
            // config has been created.
            let _unused: Vec<_> = command!(program => GIT_PROGRAM, args => GIT_CMD_CONFIG, GIT_CONFIG_USER_EMAIL, TEST_EMAIL)
                .run().await?;
            let _unused: Vec<_> =
                command!(program => GIT_PROGRAM, args => GIT_CMD_CONFIG, GIT_CONFIG_USER_NAME, TEST_USER_NAME)
                    .run()
                    .await?;

            // Disable commit signing to avoid issues with missing keys in the test
            // environment.
            let _unused: Vec<_> =
                command!(program => GIT_PROGRAM, args => GIT_CMD_CONFIG, GIT_CONFIG_COMMIT_GPGSIGN, TEST_GPG_SIGN_DISABLED)
                    .run()
                    .await?;

            // Commit the changes.
            let _unused: Vec<_> =
                command!(program => GIT_PROGRAM, args => GIT_CMD_COMMIT, "-m", TEST_INITIAL_COMMIT_MSG)
                    .run()
                    .await?;

            // Assert that the working tree is clean after committing.
            assert_eq!(
                try_is_working_tree_clean().await.result?,
                RepoStatus::Clean
            );

            ok!(())
        })
    }

    async fn test_try_is_git_repo() -> miette::Result<()> {
        with_saved_pwd!(async {
            // Test in a git repo.
            {
                let (_temp_dir_root, _initial_branch) =
                    helper_setup_git_repo_with_commit().await?;

                assert!(try_is_git_repo().await.result?);
            }

            // Test in a non-git directory.
            {
                let temp_dir_root = TempDir::try_new()?;
                try_cd(&temp_dir_root)?;
                assert!(!try_is_git_repo().await.result?);
            }

            ok!(())
        })
    }

    async fn run_status_ops_tests() -> miette::Result<()> {
        test_try_is_working_tree_clean().await?;
        test_try_is_git_repo().await?;
        ok!(())
    }

    generate_async_isolated_process_test!(
        test_status_ops_in_isolated_process,
        controller_fn,
        run_status_ops_tests,
        std::process::Stdio::null(),
        std::process::Stdio::piped(),
        std::process::Stdio::piped()
    );

    fn controller_fn(output: std::process::Output) {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success()
            || stderr.contains("panicked at")
            || stderr.contains("Test failed with error")
        {
            eprintln!("Exit status: {:?}", output.status);
            eprintln!("Stdout: {}", String::from_utf8_lossy(&output.stdout));
            eprintln!("Stderr: {stderr}");

            panic!(
                "Isolated test failed with status code {:?}: {}",
                output.status.code(),
                stderr
            );
        }
    }
}
