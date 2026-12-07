
pub fn option_indices(args: &[String]) -> Vec<usize> {
    let mut options = Vec::new();
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        if arg.is_empty() {
            index += 1;
            continue;
        }
        if arg == "--" || arg == "-" || !arg.starts_with('-') {
            break;
        }
        options.push(index);
        let eval_error = match arg.as_str() {
            "-e" => Some("-e requires an argument"),
            "--eval" => Some("--eval requires an argument"),
            "-p" => Some("-p requires an argument"),
            "--print" => Some("--print requires an argument"),
            _ => None,
        };
        if eval_error.is_some() {
            if args
                .get(index + 1)
                .is_none_or(|value| value.starts_with('-'))
            {

                return Vec::new();
            }
            index += 2;
            continue;
        }

        if matches!(
            arg.as_str(),
            "-r" | "--require"
                | "--import"
                | "--loader"
                | "--experimental-loader"
                | "--snapshot-blob"
                | "--build-snapshot-config"
                | "--redirect-warnings"
                | "--input-type"
                | "--env-file"
                | "--env-file-if-exists"
                | "--openssl-config"
                | "--icu-data-dir"
                | "--title"
                | "--watch-path"
                | "--watch-kill-signal"
        ) {
            index += 2;
        } else {
            index += 1;
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use super::option_indices;

    #[test]
    fn entry_and_operands_are_not_options() {
        for (args, expected) in [
            (vec!["entry.js", "--build-snapshot", "other.js"], vec![]),
            (vec!["--", "--snapshot-blob", "x"], vec![]),
            (vec!["-", "--redirect-warnings=x"], vec![]),
            (vec!["-r", "--build-snapshot", "entry.js"], vec![0]),
            (
                vec!["-e", "'--build-snapshot'", "--redirect-warnings=x"],
                vec![0, 2],
            ),
            (
                vec![
                    "--snapshot-blob",
                    "x",
                    "--build-snapshot",
                    "entry.js",
                    "--redirect-warnings=y",
                ],
                vec![0, 2],
            ),
        ] {
            assert_eq!(
                option_indices(&args.into_iter().map(String::from).collect::<Vec<_>>()),
                expected
            );
        }
        assert!(option_indices(&["-e".into(), "--build-snapshot".into()]).is_empty());
    }
}
