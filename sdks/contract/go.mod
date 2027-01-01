module github.com/v007m/vc-rs/sdks/contract

go 1.26

require github.com/v007m/vc-rs/sdks/go v0.0.0

require (
	go.yaml.in/yaml/v3 v3.0.6 // indirect
	google.golang.org/protobuf v1.36.12 // indirect
)

replace github.com/v007m/vc-rs/sdks/go => ../go
