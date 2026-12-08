f() { cat <<'EOF'
literal $1
EOF
cat <<-END
	tabbed
	END
}
declare -f f
